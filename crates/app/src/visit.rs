//! A project that came by a link, `…/?open=owner/name`.
//!
//! It is someone else's, and it is only being looked at. So it does not take
//! the place of what the page kept from last time until the person builds on
//! it, and with nobody connected it still shows and runs: the bench can be
//! turned around, a button pressed and a switch flipped, which is playing and
//! not building. Building asks for an account, as it does everywhere.

use eframe::egui::{self, Align2, Id, OpenUrl, Pos2, Rect, RichText, Sense, Ui, vec2};
use protobench_project::Project;
use protobench_publish::Repository;
use protobench_view::{Camera, Thing};

use crate::{
    app::{App, NARROW},
    carry,
    feature::Feature,
    github::design,
    language, store,
    text::tr,
    theme::{self, Glass, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("visit").places(&[
    ("visited", "the project being visited"),
    ("visit transport", "the bar of the run"),
    ("visit connect", "the gate"),
]);

/// Between a card and the edge of the window.
const EDGE: f32 = 10.0;
/// How tall a bar is, with the room under it.
const BAR: f32 = 54.0;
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
    /// The repository the address of the page names.
    #[cfg(target_arch = "wasm32")]
    addressed: Option<String>,
    /// The name of the project the page is called after.
    #[cfg(target_arch = "wasm32")]
    titled: String,
    /// Whether the person, with no account, asked how to connect one.
    connecting: bool,
}

/// Whether what is on the bench is the project that came by a link, with
/// nothing built on it. A switch flipped or a knob turned is not building.
pub(crate) fn is_as_it_came(linked: Option<&Project>, bench: &Project) -> bool {
    linked.is_some_and(|linked| {
        linked.repository == bench.repository && design(linked) == design(bench)
    })
}

impl App {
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
                self.visit.addressed = Some(at.clone());
            }
            self.visit.pending = Some(at);
        } else {
            let none = tr(
                "This link names no project. One that does ends in ?open=owner/name.",
                "Este link não aponta para nenhum projeto. Um que aponta termina em \
                 ?open=dono/nome.",
            );
            self.tell_for(none, LONG);
        }
    }

    /// What a link asked for did not come: that is said for longer, and the
    /// bench stays as it was.
    pub(crate) fn trouble(&mut self, text: &str) {
        if self.visit.pending.take().is_some() {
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

    /// Copies the link that opens a published project in a browser.
    pub(crate) fn copy_link(&mut self, ctx: &egui::Context, at: &Repository) {
        let link = at.link();
        ctx.copy_text(link.clone());
        let copied = tr("Link copied:", "Link copiado:");
        self.tell(&format!("{copied} {link}"));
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
        let wanted = linked.repository.clone().filter(|_| self.visit.here);
        if wanted == self.visit.addressed {
            return;
        }
        let (Ok(path), Ok(history)) = (window.location().pathname(), window.history()) else {
            return;
        };
        let address = match &wanted {
            Some(at) => format!("{path}?open={at}"),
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

    /// With no account, a project that came by a link is shown and runs: its
    /// name and whose it is, the bench to look at, and how to connect an
    /// account to build on it.
    pub(crate) fn visiting(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let narrow = rect.width() < NARROW;
        let (glass, _) = self.look(ui);
        let ctx = ui.ctx().clone();
        let t = theme::of(ui);
        let project = self.sim.opened.project.clone();
        let at = project.repository.as_deref();
        let at = at.and_then(|at| Repository::parse(at).ok());

        egui::Area::new(Id::unique("visited"))
            .anchor(Align2::LEFT_TOP, vec2(EDGE, EDGE))
            .show(&ctx, |ui| {
                glass.panel(ui, 14, egui::Margin::symmetric(8, 6), |ui| {
                    ui.horizontal(|ui| {
                        ui.set_height(34.0);
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let wide = rect.width();
                        let room = if narrow {
                            wide - 124.0
                        } else {
                            wide / 2.0 - 330.0
                        };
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
        let below = if narrow { EDGE + BAR } else { EDGE };
        egui::Area::new(Id::unique("visit transport"))
            .anchor(Align2::CENTER_TOP, vec2(0.0, below))
            .show(&ctx, |ui| self.run_alone(ui, glass));
        egui::Area::new(Id::unique("visit status"))
            .anchor(Align2::CENTER_TOP, vec2(0.0, below + BAR))
            .interactable(false)
            .show(&ctx, |ui| self.status(ui, glass, glass.whole.width()));

        let wide = (rect.width() - 64.0).min(400.0);
        let asked = self.visit.connecting || self.github.code.is_some();
        egui::Area::new(Id::unique("visit connect"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -28.0))
            .show(&ctx, |ui| {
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
                    let connect = tr("Connect to build", "Conectar para montar");
                    if theme::button(ui, icon::SHARE, connect, t.ink).clicked() {
                        self.visit.connecting = true;
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use protobench_project::Kind;

    use super::*;
    use crate::Opened;

    fn crossing() -> Project {
        let mut project =
            Project::read(include_str!("../../../examples/crossing/crossing.json")).unwrap();
        project.repository = Some("grace/crossing".to_owned());
        project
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
