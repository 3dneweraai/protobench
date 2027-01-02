use eframe::{
    egui::{
        self, Align2, Color32, CursorIcon, Id, Pos2, Rect, Sense, Stroke, StrokeKind, TextureId,
        Ui, Vec2, pos2, vec2,
    },
    egui_wgpu::RenderState,
    wgpu,
};
use protobench_project::{Along, Copied, Kind, Terminal};
use protobench_view::{Camera, Frame, Ghost, Look, Renderer, Thing};

pub(crate) use crate::carry::{Carry, Shown};
use crate::{
    Opened,
    bars::{Bar, Bars},
    carry, choose,
    code::Code,
    column::Column,
    explain, feature,
    files::one_line,
    github::Github,
    inspect::Inside,
    keys, library,
    monitor::Talk,
    scope::Scope,
    select::{Group, Naming},
    sharing,
    shelf::Shelf,
    sim::Sim,
    sound::Speaker,
    states::States,
    store,
    theme::{self, Glass},
};

/// Between the panels and the edge of the window.
pub(crate) const EDGE: f32 = 10.0;
/// How tall the toolbar is, with its margins.
pub(crate) const BAR: f32 = 46.0;
pub(crate) const INSPECTOR: f32 = 292.0;
const TALLEST: f32 = 700.0;
/// How tall the serial monitor is.
const MONITOR: f32 = 236.0;
/// Narrower than this, panels come from below instead of standing beside.
pub(crate) const NARROW: f32 = 980.0;

/// How wide the list of parts is in a window this wide.
fn list_width(whole: f32) -> f32 {
    (whole * 0.22).round().clamp(280.0, 312.0)
}

/// How much of the past the scope shows, in steps of a millisecond.
pub(crate) const SCOPE: usize = 2_000;
/// The side of the picture of a part, in pixels.
const PORTRAIT: u32 = 160;

/// The window.
// Each of its switches is a thing of its own that is on or off.
#[allow(clippy::struct_excessive_bools)]
pub struct App {
    pub(crate) sim: Sim,
    pub(crate) gpu: RenderState,
    pub(crate) renderer: Renderer,
    /// The bench, and the bench through frosted glass.
    picture: Option<(TextureId, TextureId)>,
    /// One of each kind of part.
    pub(crate) portraits: Vec<TextureId>,
    pub(crate) camera: Option<Camera>,
    /// Where the camera is on its way to.
    pub(crate) flight: Option<Camera>,
    /// The notes of the bench, as they are written and moved.
    pub(crate) notes: crate::notes::Notes,
    /// Whether what is selected has the names of its pins around it.
    pub(crate) names_pins: bool,
    /// The angle to go back to from straight above.
    pub(crate) before_above: crate::above::Before,
    /// The view that takes in everything.
    whole: Option<Camera>,
    /// The window.
    pub(crate) whole_rect: Rect,
    /// The part on the scope.
    pub(crate) chosen: usize,
    /// What is selected.
    pub(crate) asked: Option<Thing>,
    /// The parts that are selected with it, when they are more than one.
    pub(crate) group: Group,
    /// The name being typed for a part.
    pub(crate) naming: Option<Naming>,
    /// What is under the pointer.
    pub(crate) pointed: Option<Thing>,
    /// The part being held down.
    pub(crate) held: Option<usize>,
    /// What the buzzers of the bench are heard from.
    pub(crate) speaker: Speaker,
    /// Whether the buzzers are not to be heard. A page starts so: a browser
    /// lets it sound only after a person has clicked on it.
    pub(crate) muted: bool,
    /// What the pointer went down on, until it is known what for.
    pub(crate) grabbed: Option<Thing>,
    /// Whether something was just put down, with the pointer still on it:
    /// the click that put it there asks for nothing else.
    pub(crate) put: bool,
    /// The part a value is being typed for.
    pub(crate) typed_for: Option<usize>,
    /// Whether something was being typed into in the last frame.
    pub(crate) typing: bool,
    /// What is in hand.
    pub(crate) carry: Option<Carry>,
    /// The parts that were copied last, here or in what was pasted.
    pub(crate) copied: Option<Copied>,
    /// What was on the bench before, and after: each with its program.
    pub(crate) past: Vec<Opened>,
    pub(crate) future: Vec<Opened>,
    /// The versions of the project that are kept on this computer.
    pub(crate) saves: crate::saves::Keeper,
    /// And all of them, to look through and to go back to.
    pub(crate) history: crate::past::Past,
    /// What was just said, and until when.
    pub(crate) said: Option<(String, f64)>,
    pub(crate) now: f64,
    /// What is being looked for.
    pub(crate) query: String,
    /// How the list of parts is, besides.
    pub(crate) shelf: Shelf,
    /// A value being typed.
    pub(crate) typed: String,
    /// What shows over the bench.
    pub(crate) shown: Shown,
    /// Whether the list of parts shows.
    pub(crate) listed: bool,
    /// Whether the list was put away because the window began narrow, and
    /// nobody asked for it since: it comes back when the window is wide.
    put_away: bool,
    /// Whether what is selected was only just put there: nothing fades around
    /// it, for the next thing to be put down.
    pub(crate) fresh: bool,
    /// And the inspector.
    pub(crate) inspecting: bool,
    /// And the serial monitor.
    pub(crate) talk: Talk,
    /// And the oscilloscope.
    pub(crate) scope: Scope,
    /// What was opened in the place of the inspector.
    pub(crate) column: Option<&'static Column>,
    /// How the bars are set.
    pub(crate) bars: Bars,
    /// What the features keep, by the type of it.
    pub(crate) states: States,
    /// And the inside of the chip.
    pub(crate) inside: Inside,
    /// And the code of the program.
    pub(crate) code: Code,
    /// The palette over it all.
    pub(crate) palette: crate::palette::Palette,
    /// Where the panels were last drawn.
    pub(crate) panels: Vec<Rect>,
    /// The account on GitHub, and what is kept there.
    pub(crate) github: Github,
    /// The link the window was opened by, when it was by one.
    pub(crate) visit: crate::visit::Visit,
    /// The file the project came from, when it came from one.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) file: Option<crate::follow::File>,
    /// The assistants that are connected, and what they did.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) company: crate::company::Company,
    /// The files of the project, beside the bench.
    pub(crate) files: crate::files::Files,
    /// The projects on GitHub, to look through.
    pub(crate) projects: crate::projects::Browser,
    /// The picture of the bench that goes to GitHub, and those of others.
    pub(crate) pictures: crate::kept::Pictures,
    /// What was done last, for a report of what breaks.
    pub(crate) trail: crate::trail::Trail,
    /// What broke, and what the person says is done with it.
    pub(crate) offers: crate::reports::Offers,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").finish_non_exhaustive()
    }
}

/// The picture of a part for the lists, as it comes out of the box.
fn portrait_of(gpu: &RenderState, renderer: &Renderer, kind: Kind) -> TextureId {
    let hole = Terminal::Hole { row: 3, column: 15 };
    let middle = protobench_view::place(hole);
    let legs = protobench_view::legs(kind, middle, 0).unwrap_or_default();
    let ghost = Ghost::new(kind, &legs, true, &[]);
    let view = renderer.portrait(&gpu.device, &gpu.queue, &ghost, PORTRAIT);
    let linear = wgpu::FilterMode::Linear;
    let mut shown = gpu.renderer.write();
    shown.register_native_texture(&gpu.device, &view, linear)
}

impl App {
    /// The parts of the libraries of the project, and those that stand for
    /// one that is missing, are these from now on: the lists have them.
    pub(crate) fn lend(&mut self, lent: Vec<Kind>) {
        let ours = library::ours();
        for old in self.portraits.drain(ours..) {
            self.gpu.renderer.write().free_texture(&old);
        }
        library::lend(lent);
        for kind in library::pictured().split_off(ours) {
            let picture = portrait_of(&self.gpu, &self.renderer, kind);
            self.portraits.push(picture);
        }
    }

    /// A window on a project.
    pub fn new(cc: &eframe::CreationContext<'_>, opened: Opened) -> Result<Self, String> {
        let gpu = cc.wgpu_render_state.clone();
        let gpu = gpu.ok_or("the window has no graphics device")?;
        theme::apply(&cc.egui_ctx);
        let sim = Sim::to_see(opened)?;
        let renderer = Renderer::new(&gpu.device, &gpu.queue, &sim.scene);
        // Those of the libraries come after, in the first frame.
        library::lend(Vec::new());
        let kinds = library::pictured().into_iter();
        let portraits = kinds.map(|kind| portrait_of(&gpu, &renderer, kind));
        let portraits = portraits.collect();
        let parts = &sim.opened.project.parts;
        let led = parts.iter().position(|p| p.kind.package().is_one_light());
        Ok(Self {
            trail: crate::trail::Trail::new(&gpu),
            offers: crate::reports::Offers::new(&cc.egui_ctx),
            github: sharing::connect(&cc.egui_ctx, &sim.opened),
            chosen: led.unwrap_or(0),
            sim,
            gpu,
            renderer,
            picture: None,
            portraits,
            camera: None,
            flight: None,
            notes: crate::notes::Notes::default(),
            names_pins: false,
            before_above: crate::above::Before::default(),
            whole: None,
            whole_rect: Rect::from_min_size(Pos2::ZERO, vec2(1_360.0, 860.0)),
            asked: None,
            group: Group::default(),
            naming: None,
            pointed: None,
            held: None,
            speaker: Speaker::default(),
            muted: cfg!(target_arch = "wasm32"),
            grabbed: None,
            put: false,
            typed_for: None,
            typing: false,
            carry: None,
            copied: None,
            past: Vec::new(),
            future: Vec::new(),
            saves: crate::saves::keeper(),
            history: crate::past::Past::new(sharing::lines(&cc.egui_ctx)),
            said: None,
            now: 0.0,
            query: String::new(),
            shelf: Shelf::kept(),
            typed: String::new(),
            shown: store::load_shown(),
            listed: true,
            put_away: false,
            fresh: false,
            inspecting: true,
            talk: Talk::default(),
            scope: Scope::default(),
            column: None,
            bars: Bars::default(),
            states: States::default(),
            inside: Inside::default(),
            code: Code::default(),
            palette: crate::palette::Palette::kept(),
            panels: Vec::new(),
            visit: crate::visit::Visit::default(),
            #[cfg(not(target_arch = "wasm32"))]
            file: None,
            #[cfg(not(target_arch = "wasm32"))]
            company: crate::company::Company::default(),
            files: crate::files::Files::default(),
            projects: crate::projects::Browser::default(),
            pictures: crate::kept::Pictures::default(),
        })
    }

    /// Everything on the bench, in what the panels leave free, and from
    /// straight above while it is seen so.
    pub(crate) fn view_of_all(&self, rect: Rect) -> Camera {
        self.view_of_all_from(rect, self.is_above())
    }

    pub(crate) fn view_of_all_from(&self, rect: Rect, is_above: bool) -> Camera {
        let is_narrow = rect.width() < NARROW;
        // With something beside it, the bench has what that leaves.
        let room = self.room_beside(rect);
        let is_beside = room.width() < rect.width();
        let free = if is_narrow {
            rect.width()
        } else if is_beside {
            room.width() - 2.0 * EDGE
        } else {
            rect.width() - list_width(rect.width()) - INSPECTOR - 4.0 * EDGE
        };
        // The scope takes half of the window, and the bench has what is above:
        // on a phone, also above the bar at the bottom.
        let (under, over) = match self.scope.open {
            true if is_narrow => (self.under(rect) + 2.0 * EDGE + BAR + 8.0, 2.0 * BAR),
            true => (self.under(rect) + EDGE, BAR),
            false => (0.0, 0.0),
        };
        let tall = (rect.height() - under).max(1.0);
        let aspect = free / tall;
        // Back as far as it takes when parts stand far out on the desk.
        let mut camera = self.sim.scene.view(aspect);
        if is_above {
            camera = camera.from_above();
        }
        camera = camera.holding(&self.sim.scene.extent(), aspect);
        if is_narrow {
            if under == 0.0 {
                camera.target.z += 38.0;
            }
        } else if !is_beside {
            camera.target.x += 5.0;
            camera.zoom(1.08);
        }
        if self.sim.scene.reaches_front() {
            camera.target.z += 9.0;
            camera.zoom(0.9);
        }
        if is_beside {
            let aside = room.center().x - rect.center().x;
            camera.pan(glam::Vec2::new(aside, 0.0), rect.height());
        }
        if under > 0.0 {
            camera.zoom(tall / rect.height());
            // The bars at the top are over it as well.
            let up = (under - EDGE - over) / 2.0;
            camera.pan(glam::Vec2::new(0.0, -up - 16.0), rect.height());
        }
        camera
    }

    /// Goes back to where everything shows.
    pub(crate) fn see_all(&mut self) {
        let rect = self.whole_rect;
        self.flight = Some(self.view_of_all(rect));
    }

    /// Goes near something of the bench. Whether it has a place to go to.
    pub(crate) fn see_up_close(&mut self, thing: Thing) -> bool {
        let body = self.sim.scene.body(thing);
        let near = self.camera.zip(body);
        let near = near.map(|(camera, body)| camera.close_to(&body));
        self.flight = near.or(self.flight);
        near.is_some()
    }

    /// Whether it is where everything shows, or on its way there.
    pub(crate) fn is_seeing_all(&self) -> bool {
        let now = self.flight.or(self.camera).zip(self.whole);
        now.is_none_or(|(now, whole)| {
            (now.distance - whole.distance).abs() < 0.5 && now.target.distance(whole.target) < 0.5
        })
    }

    /// How tall the instrument under the bench is: the scope or the serial
    /// monitor, one at a time.
    pub(crate) fn under(&self, whole: Rect) -> f32 {
        if self.scope.open && whole.width() < NARROW {
            // From below the bars at the top, at most.
            let room = whole.height() - 3.0 * (EDGE + BAR + 8.0);
            Self::scope_height(whole.width() - 2.0 * EDGE).min(room)
        } else if self.scope.open {
            let tall = whole.height() - 2.0 * EDGE - BAR - 8.0;
            // Half of a low window at most: the bench keeps the other half.
            let half = (whole.height() * 0.5).max(280.0);
            Self::scope_height(self.instrument(whole).0)
                .min(tall)
                .min(half)
        } else if self.talk.open {
            let wide = self.instrument(whole).0.min(620.0);
            let is_folded = wide < crate::monitor::FOLDED;
            MONITOR + if is_folded { crate::monitor::FOLD } else { 0.0 }
        } else {
            0.0
        }
    }

    /// How wide that instrument may be, and how far to the side of the
    /// middle of the window it is.
    fn instrument(&self, whole: Rect) -> (f32, f32) {
        if self.has_beside() {
            let room = self.room_beside(whole);
            let aside = room.center().x - whole.center().x;
            (room.width() - 2.0 * EDGE, aside)
        } else {
            // Between the list and the inspector.
            let list = list_width(whole.width());
            let free = whole.width() - list - INSPECTOR - 6.0 * EDGE;
            // They are not as wide as each other.
            (free, (list - INSPECTOR) / 2.0)
        }
    }

    /// From where to where the bench is free, between what stands at the left
    /// of a window that is not narrow and, if it is there, what stands at the
    /// right.
    pub(crate) fn between_panels(&self, whole: Rect, is_beside: bool) -> (f32, f32) {
        let left = if self.has_beside() {
            self.room_beside(whole).left() + EDGE
        } else if self.listed {
            whole.left() + list_width(whole.width()) + 2.0 * EDGE
        } else {
            whole.left() + EDGE
        };
        let beside = if is_beside { INSPECTOR + EDGE } else { 0.0 };
        (left, whole.right() - EDGE - beside)
    }

    /// Whether a panel is over that point.
    pub(crate) fn is_covered(&self, at: Pos2) -> bool {
        self.panels.iter().any(|panel| panel.contains(at)) || self.shelf.covers(at)
    }

    /// The bench itself, filling the window. Answers its glass, for the panels.
    fn bench(&mut self, ui: &mut Ui) -> Glass {
        let rect = ui.max_rect();
        let response = ui.interact(rect, Id::unique("bench"), Sense::click_and_drag());
        let aspect = rect.width() / rect.height().max(1.0);
        if self.camera.is_none() {
            // On a phone the list covers the bench: it is asked for.
            self.put_away = self.listed && rect.width() < NARROW;
            self.listed &= !self.put_away;
        } else if self.put_away {
            // A page draws once before it knows how wide it is, and a window
            // is made wider: the list was not put away by the person.
            if self.listed {
                self.put_away = false;
            } else if rect.width() >= NARROW {
                (self.listed, self.put_away) = (true, false);
            }
        }
        let whole = self.view_of_all(rect);
        let mut camera = *self.camera.get_or_insert(whole);
        self.whole = Some(whole);
        self.whole_rect = rect;
        let ray = move |camera: &Camera, at: Pos2| {
            let at = (at - rect.min) / rect.size();
            camera.ray(glam::Vec2::new(at.x, at.y), aspect)
        };

        // A finger, or a hand in a hurry, lands a little beside.
        let slack = Camera::spread(11.0, rect.height());
        let under = |at: Pos2| self.sim.scene.point(&ray(&camera, at), slack);
        // A finger that lifts is nowhere any more, and what it tapped still
        // has a place.
        let tapped = response.clicked() || response.double_clicked();
        let tapped = response.interact_pointer_pos().filter(|_| tapped);
        self.pointed = response.hover_pos().or(tapped).and_then(under);
        let origin = ui.input(|i| i.pointer.press_origin());
        let down = response.is_pointer_button_down_on();
        let primary = ui.input(|i| i.pointer.primary_down());
        let pressed = down && ui.input(|i| i.pointer.any_pressed());
        // With one of these held, a click adds to what is selected.
        let (adds, frames) = ui.input(|i| {
            let held = i.modifiers;
            (held.shift || held.command, held.command)
        });
        let choosing = self.group.choosing;
        let adds = adds || choosing;
        if pressed && self.carry.is_none() && self.scope.picking.is_none() {
            let takes = primary && !frames;
            self.grabbed = origin.and_then(under).filter(|_| takes);
            let is_selected = self.grabbed.is_some_and(|thing| self.is_selected(thing));
            // While choosing, only what is chosen already is taken in hand.
            let frames = frames || choosing && !is_selected;
            self.group.frame = origin.filter(|_| primary && frames);
            self.grabbed = self.grabbed.filter(|_| !frames);
            self.held = match self.grabbed.filter(|_| !adds) {
                Some(Thing::Part(part)) if self.sim.is_keypad(part) => {
                    // The key under the finger: between two keys it holds
                    // nothing down.
                    let finger = origin.map(|at| ray(&camera, at));
                    let key = finger.and_then(|ray| self.sim.scene.key_at(part, &ray));
                    self.sim.key = key.unwrap_or(0);
                    key.map(|_| part)
                }
                Some(Thing::Part(part)) if self.sim.is_button(part) => Some(part),
                _ => None,
            };
        }
        // Two fingers are on the desk to move it, not to take what the first
        // of them came down on.
        let fingers = ui.input(egui::InputState::multi_touch);
        if !down || fingers.is_some() && self.carry.is_none() {
            self.held = None;
            self.grabbed = None;
        }
        if fingers.is_some() {
            self.group.frame = None;
        }
        self.finger_rests(ui, pressed);
        let framing = self.group.frame.is_some();
        let clicked = response.clicked() && self.carry.is_none() && !self.put;
        if !ui.input(|i| i.pointer.any_down()) {
            self.put = false;
        }
        if clicked && self.picked(self.pointed, tapped) {
            // It was for the scope.
        } else if clicked && self.note_aimed(self.pointed) {
            // It was for the arrow of a note.
        } else if clicked && adds {
            // One more, or one less. Nothing else is selected with others.
            if let Some(Thing::Part(part)) = self.pointed {
                self.toggle_selected(part);
            }
        } else if clicked
            || pressed
                && self
                    .held
                    .is_some_and(|part| !self.several().contains(&part))
        {
            // A click on the empty desk asks nothing.
            self.fresh = false;
            self.group.parts.clear();
            self.asked = self.held.map(Thing::Part).or(self.pointed);
            if let Some(Thing::Part(part)) = self.asked {
                self.chosen = part;
            }
            if clicked
                && let Some((part, kind)) = self.asked.and_then(|t| carry::flips(&self.sim, t))
            {
                self.set(part, kind);
            }
        }

        // A hand that shakes is not moving anything yet.
        let far = origin.zip(ui.ctx().pointer_latest_pos());
        let far = far.is_some_and(|(from, to)| from.distance(to) > 7.0);
        let taken = matches!(
            self.grabbed,
            Some(Thing::Part(_) | Thing::Pin(_) | Thing::Hole(_) | Thing::Leg { .. })
        );
        if down
            && far
            && taken
            && let Some(thing) = self.grabbed
        {
            if let Thing::Part(part) = thing
                && self.is_locked(part)
            {
                // It stays under the finger, and so does the desk.
                self.stays(part);
            } else {
                self.grabbed = None;
                self.held = None;
                self.finger_leaves();
                let from = origin.map(|at| ray(&camera, at));
                if !self.grab_together(thing, from) {
                    self.grab(thing);
                }
            }
        }
        self.carrying(ui, |at| ray(&camera, at));
        let over_bench = response.hovered() || response.dragged();

        // Two fingers slide the desk, and pinch it nearer further down; one
        // of them alone turns it.
        let pinches = fingers.is_some() && over_bench;
        if let Some(fingers) = fingers.filter(|_| over_bench) {
            let slide = fingers.translation_delta;
            camera.pan(glam::Vec2::new(slide.x, slide.y), rect.height());
        } else if self.carry.is_none() && !taken && !framing {
            let drag = response.drag_delta();
            let drag = glam::Vec2::new(drag.x, drag.y);
            let slide = camera.is_from_above()
                || ui.input(|i| i.modifiers.shift)
                || !response.dragged_by(egui::PointerButton::Primary);
            if response.dragged() && slide {
                camera.pan(drag, rect.height());
            } else if response.dragged() {
                camera.orbit(drag);
            }
        }
        let over = ui
            .ctx()
            .pointer_latest_pos()
            .is_some_and(|at| !self.is_covered(at));
        if response.hovered() || self.carry.is_some() && over {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            camera.zoom((scroll * 0.0025).exp() * pinch);
        }
        self.camera = Some(camera);
        if self.pointed.is_some() && !response.dragged() {
            ui.set_cursor_icon(CursorIcon::PointingHand);
        }

        let twice = response.double_clicked() && !adds;
        if twice
            && let Some(thing) = self.pointed
            && self.see_up_close(thing)
        {
            // On its way there.
        } else if twice {
            // On the empty desk: back to where everything shows.
            self.flight = self.whole;
        }
        let scrolled = response.hovered() && ui.input(|i| i.smooth_scroll_delta().y != 0.0);
        let takes = response.dragged() || scrolled || pinches;
        if let Some(there) = self.fly(ui, camera, takes) {
            camera = there;
            self.camera = Some(camera);
        }

        let glass = self.draw(ui, &camera);
        let circuit = self.circuit();
        let is_faded = circuit.as_deref().is_some_and(|on| on.contains(&true));
        self.names_of_holes(ui, is_faded);
        let t = theme::of(ui);
        self.current(ui, circuit.as_deref());
        self.stores(ui, circuit.as_deref());
        self.sound(ui);
        // What fades around it already says what a circuit is.
        let around = Stroke::new(1.8, t.accent);
        let away = self.away();
        for part in self.several().iter().copied().map(Thing::Part) {
            if !away.contains(&part) {
                self.outline(ui, part, around);
            }
        }
        let alone = circuit.is_none() && self.several().is_empty();
        if let Some(thing) = self.asked.filter(|_| alone) {
            self.outline(ui, thing, around);
        }
        self.mark_on_bench(ui);
        self.pin_names(ui);
        let mut taken = self.names_around(ui);
        taken.extend(self.notes_on_bench(ui, false));
        let taken = self.tags(ui, circuit.as_deref(), taken);
        let taken = self.selftest_marks(ui, taken, None);
        self.problem_marks(ui, taken);
        self.probes(ui);
        #[cfg(not(target_arch = "wasm32"))]
        self.marked(ui);
        self.in_hand(ui, rect);
        self.framing(ui);
        let quiet = self.carry.is_none() && !response.dragged();
        if let Some(thing) = self.pointed.filter(|_| quiet) {
            if self.asked != Some(thing) {
                self.outline(ui, thing, Stroke::new(1.2, t.accent.gamma_multiply(0.7)));
            }
            if let Some(at) = response.hover_pos().filter(|_| self.held.is_none()) {
                self.name(ui, thing, at);
            }
        }
        glass
    }

    /// What something is called, beside the pointer.
    fn name(&self, ui: &Ui, thing: Thing, at: Pos2) {
        let t = theme::of(ui);
        let name = explain::name(thing, &self.sim);
        // A long name does not leave the window.
        let widest = ui.max_rect().width() - 40.0;
        let text = one_line(ui, &name, theme::medium(12.0), t.ink, widest);
        let size = text.size() + vec2(18.0, 10.0);
        let mut corner = at + vec2(16.0, 18.0);
        corner.x = corner.x.min(ui.max_rect().right() - size.x - 8.0);
        let label = Rect::from_min_size(corner, size);
        let edge = Stroke::new(1.0, t.rule_strong);
        ui.painter()
            .rect(label, 7.0, t.surface, edge, StrokeKind::Inside);
        ui.painter().galley(corner + vec2(9.0, 5.0), text, t.ink);
    }

    /// Draws the bench in 3D over the whole window.
    pub(crate) fn draw(&mut self, ui: &Ui, camera: &Camera) -> Glass {
        let rect = ui.max_rect();
        let scale = ui.pixels_per_point();
        // A window is a few thousand pixels wide at most, and never negative.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let side = |points: f32| (points * scale).round().clamp(1.0, 8_192.0) as u32;
        let look = if ui.visuals().dark_mode {
            Look::Night
        } else {
            Look::Day
        };
        let focus = self.focus(self.circuit().as_deref());
        let hidden = self.away();
        let spins = self.sim.spins();
        let screens = self.sim.screens();
        let panels = self.sim.panels();
        let pictures = self.sim.pictures();
        let frame = Frame {
            spins: &spins,
            screens: &screens,
            panels: &panels,
            pictures: &pictures,
            focus: &focus,
            hidden: &hidden,
            camera,
            look,
            lamps: &self.sim.lamps,
            pressed: &self.sim.pressed,
        };
        let size = (side(rect.width()), side(rect.height()));
        let RenderState { device, queue, .. } = &self.gpu;
        let (view, fresh) = self.renderer.draw(device, queue, size, &frame);
        let view = view.clone();
        let soft = self.renderer.glass().cloned();
        let soft = soft.unwrap_or_else(|| view.clone());
        let mut shown = self.gpu.renderer.write();
        let filter = wgpu::FilterMode::Linear;
        let (picture, glass) = *self.picture.get_or_insert_with(|| {
            (
                shown.register_native_texture(device, &view, filter),
                shown.register_native_texture(device, &soft, filter),
            )
        });
        if fresh {
            shown.update_egui_texture_from_wgpu_texture(device, &view, filter, picture);
            shown.update_egui_texture_from_wgpu_texture(device, &soft, filter, glass);
        }
        drop(shown);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(picture, rect, whole, Color32::WHITE);
        Glass {
            picture: glass,
            whole: rect,
        }
    }

    /// Which stretches the circuit being asked about goes along.
    fn circuit(&self) -> Option<Vec<bool>> {
        // With several selected, none of them hides the others.
        let alone = !self.fresh && !self.group.choosing && self.several().is_empty();
        let asked = self.asked.filter(|_| alone)?;
        let (at, terminal) = explain::entry(asked, &self.sim)?;
        Some(self.sim.paths.circuit(at, terminal))
    }

    /// The things to keep in sight while the rest fades.
    fn focus(&self, circuit: Option<&[bool]>) -> Vec<Thing> {
        let links = self.sim.paths.links().iter();
        let on = links
            .zip(circuit.unwrap_or_default())
            .filter(|(_, on)| **on);
        on.filter_map(|(link, _)| match link.along {
            Along::Wire(n) => Some(Thing::Wire(n)),
            Along::Part(n) => Some(Thing::Part(n)),
            Along::Strip => None,
        })
        .collect()
    }
}

impl App {
    /// Lets the buzzers that sound now be heard, unless they are muted. A
    /// note is heard as it is however slowly time is made to go: slowed down
    /// with it, most would be too low to hear.
    pub(crate) fn play(&mut self) {
        let voices = if self.muted {
            Vec::new()
        } else {
            self.sim.voices()
        };
        self.speaker.play(&voices);
    }

    /// What was said goes away by itself, and nothing is drawn for it after.
    fn forget_what_was_said(&mut self, ctx: &egui::Context) {
        match self.said.as_ref().map(|(_, until)| until - self.now) {
            Some(left) if left > 0.0 => {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
            Some(_) => self.said = None,
            None => {}
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.now = ui.input(|i| i.time);
        self.trail_frame(ui);
        self.finger_stays(ui.ctx());
        self.keys_anywhere(ui.ctx());
        self.reports_frame(ui.ctx());
        self.hear(ui.ctx());
        feature::each_frame(self, ui.ctx());
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.meet(ui.ctx());
            self.watch(ui.ctx());
        }
        self.code_frame(ui.ctx());
        self.keep_versions(ui.ctx());
        let seconds = ui.input(|i| i.stable_dt);
        if self.github.account.is_none() {
            self.leave_version();
            // Nothing is built before an account is connected. A project that
            // is being visited can still be played with, and heard.
            self.time_of_a_visit(f64::from(seconds));
            self.gate(ui);
            if self.sim.running {
                ui.ctx().request_repaint();
            }
            return;
        }
        self.versions_frame(ui.ctx());
        if feature::stands_in(self, ui) {
            // Another bench stands where this one does, only to be seen: the
            // circuit in order, one that is being built or that a scenario goes
            // through, or an older version.
            self.forget_what_was_said(ui.ctx());
            return;
        }
        // A report that is being asked about has all the keys. With another
        // sheet over the bench they are its own, but for the one of the
        // palette, and with the palette there they are the palette's.
        if !self.offers.is_asking() {
            self.palette_keys(ui.ctx());
        }
        if !keys::is_under_a_sheet(self) && !self.palette.has_the_keys() {
            self.bench_keys(ui.ctx());
            self.one_beside();
        }
        self.typing = ui.ctx().egui_wants_keyboard_input();
        self.hold_what_is_pressed();
        self.sim.frame(f64::from(seconds));
        self.inside_frame();
        self.play();

        let whole = ui.max_rect();
        let glass = self.bench(ui);
        self.keep_typed();
        self.keep_naming();
        let ctx = ui.ctx().clone();
        self.files_frame(&ctx);
        let narrow = whole.width() < NARROW;
        let list = list_width(whole.width());
        let mut panels = Vec::new();
        let mut panel = |name: &str, corner: Align2, offset: Vec2, add: &mut dyn FnMut(&mut Ui)| {
            let shown = egui::Area::new(Id::unique(name))
                .anchor(corner, offset)
                .constrain(true)
                .show(&ctx, add);
            panels.push(shown.response.rect);
            shown.response.rect
        };

        self.set_bars(ui);
        panel("title", Align2::LEFT_TOP, vec2(EDGE, EDGE), &mut |ui| {
            self.bar(ui, glass, Bar::Project);
        });
        let place = if narrow {
            (Align2::CENTER_BOTTOM, vec2(0.0, -EDGE))
        } else {
            (Align2::CENTER_TOP, vec2(0.0, EDGE))
        };
        panel("transport", place.0, place.1, &mut |ui| {
            self.bar(ui, glass, Bar::Run);
        });
        let place = if narrow {
            vec2(-EDGE, EDGE + BAR + 8.0)
        } else {
            vec2(-EDGE, EDGE)
        };
        panel("tools", Align2::RIGHT_TOP, place, &mut |ui| {
            self.bar(ui, glass, Bar::Views);
        });

        let below = EDGE + BAR + 8.0;
        let tall = whole.height() - below - EDGE;
        // The files stand beside the bench, or over it in a narrow window:
        // the list of parts gives them its place.
        let files = self.files.open;
        let schematic = self.has_schematic(narrow);
        // What was recorded is under all that comes from below.
        let lane = self.timeline_lane(whole);
        if lane > 0.0 {
            let (wide, place) = if narrow {
                let above = vec2(0.0, -EDGE - BAR - 8.0);
                (whole.width() - 2.0 * EDGE, above)
            } else {
                let (free, aside) = self.instrument(whole);
                (free.clamp(320.0, 760.0), vec2(aside, -EDGE))
            };
            panel("timeline", Align2::CENTER_BOTTOM, place, &mut |ui| {
                self.timeline_bar(ui, glass, wide);
            });
        }
        // What comes from below in a narrow window.
        let mut low = None;
        if files {
            let (corner, offset, size) = crate::files::place(whole, false);
            panel("files", corner, offset, &mut |ui| {
                self.browse(ui, glass, size);
            });
        }
        // Whether something stands at the right of the bench.
        let mut is_beside = false;
        let by_touch = self.has_copies_by_touch(ui);
        // One thing at a time, and what is asked about comes over it.
        let column = self.column_shown();
        if narrow && files {
            // They take the window: nothing else comes from below.
        } else if narrow {
            let wide = whole.width() - 2.0 * EDGE;
            let above = vec2(0.0, -EDGE - BAR - 8.0 - lane);
            let part = matches!(
                self.carry,
                Some(Carry::Part { .. } | Carry::Several(_) | Carry::Copies(_))
            );
            if self.listed && !part {
                // Up to the tools, in a window that is not tall.
                let most = tall - 2.0 * (BAR + 8.0);
                let size = vec2(wide, (whole.height() * 0.56).min(most).max(180.0));
                panel("list", Align2::CENTER_BOTTOM, above, &mut |ui| {
                    self.list(ui, glass, size, true);
                });
            } else if by_touch {
                low = Some(panel("copies", Align2::CENTER_BOTTOM, above, &mut |ui| {
                    self.copies_bar(ui, glass);
                }));
            } else if self.group.choosing {
                if self.carry.is_none() {
                    low = Some(panel("choosing", Align2::CENTER_BOTTOM, above, &mut |ui| {
                        self.choosing_bar(ui, glass);
                    }));
                }
            } else if let Some(column) = column.filter(|_| self.carry.is_none()) {
                let size = column.low(whole);
                low = Some(panel(
                    column.name,
                    Align2::CENTER_BOTTOM,
                    above,
                    &mut |ui| (column.draw)(self, ui, glass, size),
                ));
            } else if self.asked.is_some() && self.carry.is_none() {
                let size = vec2(wide, whole.height() * 0.40);
                low = Some(panel(
                    "inspector",
                    Align2::CENTER_BOTTOM,
                    above,
                    &mut |ui| {
                        self.inspector(ui, glass, size);
                    },
                ));
            } else if self.talk.open && self.carry.is_none() {
                let size = vec2(wide, whole.height() * 0.40);
                low = Some(panel("monitor", Align2::CENTER_BOTTOM, above, &mut |ui| {
                    self.monitor(ui, glass, size);
                }));
            } else if self.scope.open && self.carry.is_none() {
                let size = vec2(wide, self.under(whole));
                low = Some(panel("scope", Align2::CENTER_BOTTOM, above, &mut |ui| {
                    self.oscilloscope(ui, glass, size);
                }));
            }
        } else {
            let under = self.under(whole);
            let raised = under + lane;
            let beside = files || schematic;
            if self.listed && !beside {
                // Never a tower: what does not fit scrolls.
                let size = vec2(list, tall.min(TALLEST));
                panel("list", Align2::LEFT_TOP, vec2(EDGE, below), &mut |ui| {
                    self.list(ui, glass, size, false);
                });
            } else {
                // A guide asked for from the inspector shows by itself.
                let left = self.room_beside(whole).left();
                self.card_that_stays(&ctx, glass, pos2(left + EDGE, below));
            }
            // Beside something the bench is small: the inspector comes over it
            // only for what is asked about.
            let is_asked = self.inspecting && self.asked.is_some();
            is_beside = is_asked || column.is_some() || self.inspecting && !beside;
            if is_beside {
                let under = if beside && raised > 0.0 {
                    raised + 8.0
                } else {
                    0.0
                };
                let size = vec2(INSPECTOR, (tall - under).max(120.0));
                panel(
                    "inspector",
                    Align2::RIGHT_TOP,
                    vec2(-EDGE, below),
                    &mut |ui| match column {
                        Some(column) => (column.draw)(self, ui, glass, size),
                        None => self.inspector(ui, glass, size),
                    },
                );
            }
            if self.arranges_alone(is_beside) {
                let (_, right) = self.between_panels(whole, is_beside);
                let place = vec2(right - whole.right(), below);
                panel("arranges", Align2::RIGHT_TOP, place, &mut |ui| {
                    self.arrange_alone(ui, glass);
                });
            }
            let (free, aside) = self.instrument(whole);
            let place = vec2(aside, -EDGE - lane);
            if self.scope.open {
                let size = vec2(free.clamp(320.0, 760.0), under);
                panel("scope", Align2::CENTER_BOTTOM, place, &mut |ui| {
                    self.oscilloscope(ui, glass, size);
                });
            } else if self.talk.open {
                let size = vec2(free.clamp(320.0, 620.0), under);
                panel("monitor", Align2::CENTER_BOTTOM, place, &mut |ui| {
                    self.monitor(ui, glass, size);
                });
            }
        }
        if schematic {
            let (corner, offset, mut size) = crate::files::place(whole, false);
            if let Some(low) = low {
                // It ends where that starts.
                size.y = (low.top() - 8.0 - offset.y).max(120.0);
            }
            panel("schematic", corner, offset, &mut |ui| {
                self.schematic(ui, glass, size);
            });
        } else {
            self.nothing_pointed();
        }
        // Who else is at work, beside the title: after the list of parts, or
        // after the files.
        #[cfg(not(target_arch = "wasm32"))]
        let lower = {
            let with = self.has_company() && !(narrow && (files || schematic));
            let (at, free) = if narrow {
                let at = vec2(EDGE, EDGE + 2.0 * (BAR + 8.0));
                (at, whole.width() - 2.0 * EDGE)
            } else if self.has_beside() {
                let room = self.room_beside(whole);
                (vec2(room.left() + EDGE, below), room.width() - 2.0 * EDGE)
            } else if self.listed {
                (vec2(list + 2.0 * EDGE, below), f32::INFINITY)
            } else {
                (vec2(EDGE, below), f32::INFINITY)
            };
            if with {
                panel("company", Align2::LEFT_TOP, at, &mut |ui| {
                    self.company(ui, glass, free);
                });
            }
            if narrow && with { 42.0 } else { 0.0 }
        };
        #[cfg(target_arch = "wasm32")]
        let lower = 0.0;
        // The line that says things is between the panels, over none of them.
        let (up, room) = if narrow {
            let down = EDGE + 2.0 * BAR + 20.0 + lower;
            ((Align2::CENTER_TOP, vec2(0.0, down)), whole.width())
        } else {
            let (left, right) = self.between_panels(whole, is_beside);
            let middle = f32::midpoint(left, right) - whole.center().x;
            let above = if self.talk.open || self.scope.open {
                self.under(whole) + 8.0
            } else {
                0.0
            };
            let at = (Align2::CENTER_BOTTOM, vec2(middle, -EDGE - above - lane));
            (at, right - left + 2.0 * EDGE)
        };
        let chooses = self.group.choosing && self.carry.is_none();
        let up = if (chooses || by_touch) && !narrow {
            // What is said goes over the bar.
            let name = if by_touch { "copies" } else { "choosing" };
            panel(name, up.0, up.1, &mut |ui| {
                if by_touch {
                    self.copies_bar(ui, glass);
                } else {
                    self.choosing_bar(ui, glass);
                }
            });
            (up.0, up.1 - vec2(0.0, choose::TALL + 8.0))
        } else {
            up
        };
        self.note_editor(&ctx, glass);
        // Not among the panels: a part can be put down through it.
        egui::Area::new(Id::unique("status"))
            .anchor(up.0, up.1)
            .interactable(false)
            .show(&ctx, |ui| {
                // Over a sheet, it is said there.
                if !feature::sheets().any(|sheet| sheet.draw.is_some() && (sheet.is_open)(self)) {
                    self.status(ui, glass, room);
                }
            });
        for sheet in feature::sheets().filter_map(|sheet| sheet.draw) {
            sheet(self, &ctx, glass);
        }
        self.palette(&ctx, glass);
        self.panels = panels;
        self.forget_what_was_said(&ctx);
        let runs = self.sim.running && self.sim.error.is_none();
        if runs || self.held.is_some() || self.carry.is_some() || self.has_just_broken() {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::{Kind, Project};

    use super::*;
    use crate::text::tr;

    pub(crate) fn window(size: Vec2, theme: egui::Theme) -> Harness<'static, App> {
        Harness::builder()
            .with_size(size)
            .with_theme(theme)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(|cc| App::new(cc, Opened::blink().unwrap()).unwrap())
    }

    /// Writes what the window looks like to `$PROTOBENCH_PICTURES`, if set.
    pub(crate) fn picture(harness: &mut Harness<'static, App>, name: &str) {
        if let Some(folder) = std::env::var_os("PROTOBENCH_PICTURES") {
            let path = std::path::Path::new(&folder).join(name);
            harness.render().unwrap().save(path).unwrap();
        }
    }

    // A test runner on a pull request may have no GPU, so these wait to be
    // asked for.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_person_can_press_the_button_on_the_bench() {
        let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Dark);
        harness.run_steps(6);
        picture(&mut harness, "night.png");
        let app = harness.state();
        let button = app.sim.scene.bodies[2];
        let middle = (button.min + button.max) / 2.0;
        let aspect = 1360.0 / 860.0;
        let at = app.camera.unwrap().project(middle, aspect).unwrap();
        let at = pos2(at.x * 1360.0, at.y * 860.0);
        assert!(app.sim.lamps[0] < 0.01);

        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(4);
        assert_eq!(harness.state().held, Some(2));
        assert!(harness.state().sim.lamps[0] > 0.3);
        picture(&mut harness, "pressed.png");

        harness.drop_at(at);
        harness.run_steps(4);
        assert_eq!(harness.state().held, None);
        assert!(harness.state().sim.lamps[0] < 0.01);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn it_pauses_and_starts_over() {
        let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Light);
        harness.run_steps(6);
        picture(&mut harness, "day.png");
        let name = tr("Pause", "Pausar");
        harness.get_by_label(name).click();
        harness.run_steps(2);
        let paused = harness.state().sim.seconds();
        assert!(paused > 0.05);
        harness.run_steps(3);
        assert!((harness.state().sim.seconds() - paused).abs() < 1e-12);
        harness.get_by_label(tr("Start over", "Recomeçar")).click();
        harness.run_steps(2);
        assert!(harness.state().sim.seconds() < 1e-12);
    }

    /// Where something is in a window of this size.
    pub(crate) fn place(harness: &Harness<'static, App>, thing: Thing, size: Vec2) -> Pos2 {
        let app = harness.state();
        let mut top = app.sim.scene.top(thing).unwrap();
        if let Thing::Wire(n) = thing {
            // On the breadboard, clear of the cards.
            let path = app.sim.scene.wire_path(n).unwrap();
            top = path[path.len() * 3 / 4];
        }
        if thing == Thing::Chip {
            // Clear of the wire that hangs over its middle.
            top.x += 12.0;
        }
        let at = app.camera.unwrap().project(top, size.x / size.y).unwrap();
        pos2(at.x * size.x, at.y * size.y)
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_click_on_anything_explains_it() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(4);
        let pin = Thing::Pin(protobench_project::Terminal::Digital(9));
        for (thing, picture_name) in [
            (Thing::Chip, "chip.png"),
            (Thing::Usb, "usb.png"),
            (Thing::Tiny(0), "tiny.png"),
            (Thing::Tiny(8), "tiny-capacitor.png"),
            (pin, "pin.png"),
            (Thing::Part(1), "led.png"),
            (Thing::Wire(0), "wire.png"),
        ] {
            let at = place(&harness, thing, size);
            harness.hover_at(at);
            harness.run_steps(1);
            harness.drag_at(at);
            harness.run_steps(1);
            harness.drop_at(at);
            harness.run_steps(2);
            assert_eq!(harness.state().asked, Some(thing));
            let name = explain::name(thing, &harness.state().sim);
            assert!(harness.query_all_by_label(&name).next().is_some(), "{name}");
            picture(&mut harness, picture_name);
            if matches!(thing, Thing::Part(_)) {
                // The panel grew to what it shows now.
                harness.run_steps(2);
                let button = harness.get_by_label(tr("Remove", "Apagar")).rect();
                let whole = harness.state().panels.iter();
                assert!(whole.clone().any(|panel| panel.contains_rect(button)));
                let tallest = whole.map(Rect::height).fold(0.0, f32::max);
                assert!(tallest > 480.0 && tallest < 760.0, "{tallest}");
            }
        }
        harness.get_by_label(tr("Close", "Fechar")).click();
        harness.run_steps(2);
        assert_eq!(harness.state().asked, None);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_list_of_parts_comes_back_when_a_window_that_began_narrow_is_wide() {
        let name = tr("List of parts", "Lista de componentes");
        let wide = vec2(1360.0, 860.0);
        // A page draws before it knows its size, and a window is made wider.
        let mut harness = window(vec2(390.0, 760.0), egui::Theme::Dark);
        harness.run_steps(2);
        assert!(!harness.state().listed);
        harness.set_size(wide);
        harness.run_steps(3);
        assert!(harness.state().listed);
        // Put away by the person, it stays away at any width.
        harness.get_by_label(name).click();
        harness.run_steps(2);
        assert!(!harness.state().listed);
        harness.set_size(vec2(390.0, 760.0));
        harness.run_steps(2);
        harness.set_size(wide);
        harness.run_steps(3);
        assert!(!harness.state().listed);

        // On a phone it is asked for and closed again, and a wide window
        // after that leaves it as the person did.
        let mut harness = window(vec2(390.0, 760.0), egui::Theme::Dark);
        harness.run_steps(4);
        assert!(!harness.state().listed);
        for shows in [true, false] {
            harness.get_by_label(name).click();
            harness.run_steps(2);
            assert_eq!(harness.state().listed, shows);
        }
        harness.set_size(wide);
        harness.run_steps(3);
        assert!(!harness.state().listed);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn it_fits_a_phone() {
        let mut harness = window(vec2(390.0, 760.0), egui::Theme::Dark);
        harness.run_steps(6);
        picture(&mut harness, "phone.png");
        harness
            .get_by_label(tr("List of parts", "Lista de componentes"))
            .click();
        harness.run_steps(2);
        picture(&mut harness, "phone-list.png");
        harness
            .get_by_label(tr("List of parts", "Lista de componentes"))
            .click();
        harness.run_steps(2);
        let at = place(&harness, Thing::Chip, vec2(390.0, 760.0));
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(1);
        harness.drop_at(at);
        harness.run_steps(2);
        assert_eq!(harness.state().asked, Some(Thing::Chip));
        picture(&mut harness, "phone-chip.png");
    }

    fn named(legs: &[Terminal]) -> Vec<String> {
        legs.iter().map(ToString::to_string).collect()
    }

    /// Where a hole or a pin is in the window.
    pub(crate) fn at(harness: &Harness<'static, App>, name: &str, size: Vec2) -> Pos2 {
        let scene = &harness.state().sim.scene;
        let hole = scene.place(Terminal::parse(name).unwrap());
        let camera = harness.state().camera.unwrap();
        let at = camera.project(hole, size.x / size.y).unwrap();
        pos2(at.x * size.x, at.y * size.y)
    }

    pub(crate) fn drag(harness: &mut Harness<'static, App>, from: Pos2, to: Pos2) {
        harness.hover_at(from);
        harness.run_steps(1);
        harness.drag_at(from);
        harness.run_steps(1);
        harness.hover_at(from.lerp(to, 0.5));
        harness.run_steps(1);
        harness.hover_at(to);
        harness.run_steps(2);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_circuit_can_be_built_by_hand() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(3);
        harness
            .get_by_label(tr("New project", "Projeto novo"))
            .click();
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project.parts, []);
        picture(&mut harness, "empty.png");

        // An LED and a resistor from the list, each let go over its holes.
        for (name, one, other, shot) in [
            ("LED", "c12", "c13", "carry-led.png"),
            ("Resistor", "b8", "b12", "carry-resistor.png"),
        ] {
            harness.state_mut().query = name.to_owned();
            harness.run_steps(3);
            let from = harness.get_by_label(name).rect().center();
            let middle = at(&harness, one, size).lerp(at(&harness, other, size), 0.5);
            drag(&mut harness, from, middle);
            picture(&mut harness, shot);
            harness.drop_at(middle);
            harness.run_steps(2);
            let project = &harness.state().sim.opened.project;
            let legs = named(&project.parts.last().unwrap().legs);
            assert_eq!(legs, [one, other]);
        }

        // And wires, pulled from pin to hole.
        for (from, to) in [("D8", "a8"), ("a13", "B-13"), ("GND", "B-5")] {
            let (from, to) = (at(&harness, from, size), at(&harness, to, size));
            drag(&mut harness, from, to);
            picture(&mut harness, "carry-wire.png");
            harness.drop_at(to);
            harness.run_steps(2);
        }
        let app = harness.state();
        assert_eq!(app.sim.opened.project.wires.len(), 3);
        // Nothing lights it yet: the program of a new project does nothing.
        harness.run_steps(8);
        assert!(harness.state().sim.wire_current(0) < 0.001);
        // Given a program that blinks, as a `.hex` let go over the window, it
        // works: the program lights it.
        let [.., blink] = &crate::EXAMPLES;
        harness.state_mut().load_hex("blink.hex", blink.hex);
        harness.run_steps(8);
        assert!(harness.state().sim.wire_current(0) > 0.005);
        picture(&mut harness, "built.png");

        // The last wire is selected, so this takes it away; and undo brings it
        // back.
        harness.key_press(egui::Key::Delete);
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project.wires.len(), 2);
        harness.get_by_label(tr("Undo", "Desfazer")).click();
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project.wires.len(), 3);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn nothing_goes_wrong_under_a_hand_in_a_hurry() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(4);
        let led = Thing::Part(1);

        // A finger taps: it goes down, comes up, and is nowhere any more.
        let on = place(&harness, led, size);
        let button = |pressed| egui::Event::PointerButton {
            pos: on,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        harness.event(egui::Event::PointerMoved(on));
        harness.event(button(true));
        harness.run_steps(1);
        harness.event(button(false));
        harness.event(egui::Event::PointerGone);
        harness.run_steps(2);
        assert_eq!(harness.state().asked, Some(led));

        // Escape in the search empties it, and what is selected stays so.
        let field = pos2(130.0, 91.0);
        harness.hover_at(field);
        harness.drag_at(field);
        harness.drop_at(field);
        harness.run_steps(2);
        harness.state_mut().query = "led".to_owned();
        harness.run_steps(1);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert_eq!(harness.state().query, "");
        assert_eq!(harness.state().asked, Some(led));

        // The bench is built again under a hand that is down on a part: the
        // hand holds nothing, and nothing breaks when it moves.
        harness.hover_at(on);
        harness.drag_at(on);
        harness.run_steps(1);
        assert_eq!(harness.state().grabbed, Some(led));
        // Undo waits for the hand.
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run_steps(1);
        assert_eq!(harness.state().sim.opened.project.parts.len(), 3);
        harness.state_mut().change(|project| {
            project.remove_part(2);
            project.remove_part(1);
        });
        harness.hover_at(on + vec2(40.0, 0.0));
        harness.run_steps(2);
        assert_eq!(harness.state().grabbed, None);
        assert_eq!(harness.state().carry, None);
        harness.drop_at(on + vec2(40.0, 0.0));
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project.parts.len(), 1);

        // A switch put down with a click is not flipped by that same click.
        harness
            .state_mut()
            .pick_up(Kind::ours("switch").with("closed", 0.0), true);
        let hole = at(&harness, "c20", size);
        harness.hover_at(hole);
        harness.run_steps(2);
        harness.drag_at(hole);
        harness.run_steps(1);
        harness.drop_at(hole);
        harness.run_steps(2);
        let app = harness.state();
        let parts = &app.sim.opened.project.parts;
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1].kind, Kind::ours("switch").with("closed", 0.0));
        assert_eq!(app.asked, Some(Thing::Part(1)));
        assert!(app.fresh);

        // What was said goes away by itself, and is not kept after.
        harness.state_mut().tell("Said.");
        harness.run_steps(10);
        assert!(harness.state().said.is_some());
        harness.run_steps(300);
        assert_eq!(harness.state().said, None);

        // A name too long for the bar is cut where the bar in the middle
        // starts, in a wide window and in one that is barely so.
        for wide in [1360.0, 1000.0] {
            let mut harness = window(vec2(wide, 760.0), egui::Theme::Dark);
            let name = "A night light that comes on in the dark, by the hands of an assistant";
            harness.state_mut().sim.opened.project.name = name.to_owned();
            harness.run_steps(4);
            picture(&mut harness, &format!("long-name-{wide}.png"));
            let panels = &harness.state().panels;
            let (title, transport) = (panels[0], panels[1]);
            assert!(title.right() < transport.left(), "{title:?} {transport:?}");
            let star = harness.get_by_label(tr("Build with AI", "Criar com IA"));
            assert!(star.rect().right() < transport.left());
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn two_fingers_slide_the_desk_and_take_nothing_with_them() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(4);
        let before = harness.state().camera.unwrap();
        let project = harness.state().sim.opened.project.clone();
        // The first finger comes down on a part, as a pointer too, and the
        // second beside it.
        let on = place(&harness, Thing::Part(1), size);
        let finger = |id: u64, phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(id),
            phase,
            pos,
            force: None,
        };
        let beside = vec2(60.0, 10.0);
        harness.event(egui::Event::PointerMoved(on));
        harness.event(finger(1, egui::TouchPhase::Start, on));
        harness.event(egui::Event::PointerButton {
            pos: on,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.event(finger(2, egui::TouchPhase::Start, on + beside));
        harness.run_steps(1);
        for step in 1..=6_u8 {
            let at = on + vec2(12.0, 6.0) * f32::from(step);
            harness.event(finger(1, egui::TouchPhase::Move, at));
            harness.event(egui::Event::PointerMoved(at));
            harness.event(finger(2, egui::TouchPhase::Move, at + beside));
            harness.run_steps(1);
        }
        let app = harness.state();
        let after = app.camera.unwrap();
        assert!(after.target.distance(before.target) > 5.0, "{after:?}");
        assert!((after.yaw - before.yaw).abs() < 1e-6 && (after.pitch - before.pitch).abs() < 1e-6);
        assert!((after.distance - before.distance).abs() < before.distance * 0.02);
        assert_eq!((app.carry.clone(), app.grabbed), (None, None));
        assert_eq!(app.sim.opened.project, project);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_part_moves_and_does_not_go_where_there_is_no_room() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, egui::Theme::Light);
        harness.run_steps(3);
        let button = Thing::Part(2);
        let legs = |harness: &Harness<'static, App>| {
            let project = &harness.state().sim.opened.project;
            named(&project.parts[2].legs)
        };
        let from = place(&harness, button, size);
        let to = at(&harness, "e26", size).lerp(at(&harness, "f26", size), 0.5);
        drag(&mut harness, from, to);
        harness.drop_at(to);
        harness.run_steps(2);
        assert_eq!(legs(&harness), ["e25", "f27"]);
        // Onto the legs of the LED, held free: it goes back, and says why.
        let from = place(&harness, Thing::Part(0), size);
        let to = at(&harness, "d12", size).lerp(at(&harness, "d16", size), 0.5);
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::ALT));
        drag(&mut harness, from, to);
        picture(&mut harness, "refused.png");
        harness.drop_at(to);
        harness.run_steps(2);
        let resistor = &harness.state().sim.opened.project.parts[0].legs;
        assert_eq!(named(resistor), ["c8", "c12"]);
        assert!(harness.state().said.is_some());
        picture(&mut harness, "said.png");
        // Without that key it goes in the nearest holes that are free.
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        drag(&mut harness, from, to);
        harness.drop_at(to);
        harness.run_steps(2);
        let project = &harness.state().sim.opened.project;
        let landed = &project.parts[0].legs;
        assert_ne!(named(landed), ["c8", "c12"]);
        assert_eq!(project.check(), Ok(()));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_serial_monitor_shows_what_the_board_says_and_sends_what_is_typed() {
        let talk = crate::EXAMPLES.iter().find(|e| e.firmware == "talk.hex");
        let project = Project::read(talk.unwrap().project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let led = project.parts.iter().position(|p| p.id == "D1").unwrap();
        for (size, name) in [
            (vec2(1360.0, 860.0), "monitor"),
            (vec2(390.0, 760.0), "phone"),
        ] {
            let opened = Opened {
                project: project.clone(),
                program: program.clone(),
            };
            let mut harness = Harness::builder()
                .with_size(size)
                .with_theme(egui::Theme::Dark)
                .with_step_dt(1.0 / 60.0)
                .with_max_steps(2)
                .wgpu()
                .build_eframe(move |cc| App::new(cc, opened).unwrap());
            harness.run_steps(8);
            // The board said something, and it shows that it did.
            assert!(harness.state().sim.heard.fresh && !harness.state().talk.open);
            picture(&mut harness, &format!("{name}-unread.png"));
            let monitor = tr("Serial monitor", "Monitor serial");
            harness.get_by_label(monitor).click();
            harness.run_steps(3);
            let app = harness.state();
            assert!(app.talk.open && !app.sim.heard.fresh);
            harness.get_by_label_contains("Hello. Type on, off or knob.");
            harness.get_by_label("9600 baud · 8N1");
            picture(&mut harness, &format!("{name}-hello.png"));

            // A line typed and Enter: the board does it, and says so.
            harness.state_mut().listed = false;
            harness.run_steps(2);
            let field = egui::accesskit::Role::TextInput;
            harness.get_by_role(field).click();
            harness.run_steps(2);
            harness.get_by_role(field).type_text("on");
            harness.run_steps(2);
            assert_eq!(harness.state().talk.line, "on");
            harness.key_press(egui::Key::Enter);
            harness.run_steps(8);
            let app = harness.state();
            assert_eq!(app.talk.line, "");
            assert!(app.sim.lamps[app.sim.scene.lamp_of[led][0]] > 0.9);
            harness.get_by_label_contains("The light is on.");
            picture(&mut harness, &format!("{name}-on.png"));

            // The field is still the one typed in, and the button sends too.
            assert!(harness.get_by_role(field).is_focused());
            harness.get_by_role(field).type_text("off");
            harness.run_steps(2);
            harness.get_by_label(tr("Send", "Enviar")).click();
            harness.run_steps(8);
            let app = harness.state();
            assert!(app.sim.lamps[app.sim.scene.lamp_of[led][0]] < 0.01);
            harness.get_by_label_contains("The light is off.");
            // Typing in it is not a key of the window: nothing paused.
            assert!(app.sim.running);

            harness.get_by_label(tr("Clear", "Limpar")).click();
            harness.run_steps(2);
            assert_eq!(harness.state().sim.heard.lines().count(), 0);
            picture(&mut harness, &format!("{name}-cleared.png"));
            // The panel is one of those a part is not put down through.
            let app = harness.state();
            let at = harness.get_by_role(field).rect().center();
            assert!(app.is_covered(at));
            harness.get_by_label(tr("Close", "Fechar")).click();
            harness.run_steps(2);
            assert!(!harness.state().talk.open);
        }
    }

    /// The monitor of the filter, with what it says drawn.
    fn plots(size: Vec2, theme: egui::Theme, name: &str) {
        let mut harness = window(size, theme);
        harness.run_steps(2);
        let filter = crate::EXAMPLES.iter().find(|e| e.firmware == "filter.hex");
        let project = Project::read(filter.unwrap().project).unwrap();
        harness.state_mut().turn_to(project);
        harness.state_mut().talk.open = true;
        harness.run_steps(2);
        harness.get_by_label(tr("Plot", "Gráfico")).click();
        harness.run_steps(1);
        let span = protobench_contracts::Span::from_ms(3_000);
        harness.state_mut().sim.run_for(span);
        harness.run_steps(3);
        let app = harness.state();
        assert!(app.talk.plots);
        let whole = Rect::from_min_size(Pos2::ZERO, size);
        assert!(app.panels.iter().all(|panel| whole.contains_rect(*panel)));
        picture(&mut harness, name);
        // Under the pointer it says what each was.
        let label = tr("Plot", "Gráfico");
        let plot = harness.get_all_by_label(label).map(|node| node.rect());
        let plot = plot.max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
        harness.hover_at(plot.center());
        harness.run_steps(2);
        picture(&mut harness, &format!("under-{name}"));
        harness.get_by_label(tr("Text", "Texto")).click();
        harness.run_steps(2);
        harness.get_by_label_contains("asked:500,there:");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_numbers_a_board_says_are_drawn() {
        plots(
            vec2(1360.0, 860.0),
            egui::Theme::Dark,
            "plot-1360-night.png",
        );
        plots(vec2(1000.0, 760.0), egui::Theme::Light, "plot-1000-day.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_numbers_a_board_says_are_drawn_on_a_phone() {
        plots(vec2(390.0, 760.0), egui::Theme::Dark, "plot-390-night.png");
        plots(vec2(390.0, 760.0), egui::Theme::Light, "plot-390-day.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn every_example_opens_and_runs() {
        let size = vec2(1360.0, 860.0);
        for example in &crate::EXAMPLES {
            let project = Project::read(example.project).unwrap();
            let name = example.name[0].replace(' ', "-").to_lowercase();
            let program = Opened::program_called(&project.firmware).unwrap();
            let mut harness = Harness::builder()
                .with_size(size)
                .with_theme(egui::Theme::Dark)
                .with_step_dt(1.0 / 60.0)
                .with_max_steps(2)
                .wgpu()
                .build_eframe(move |cc| App::new(cc, Opened { project, program }).unwrap());
            harness.run_steps(40);
            let app = harness.state();
            assert_eq!(app.sim.error, None, "{name}");
            assert_eq!(app.sim.danger(), None, "{name}");
            // No part of an example is inside another.
            let parts = &app.sim.opened.project.parts;
            for (n, part) in parts.iter().enumerate() {
                if part.kind.stands_apart() || part.is_loose() {
                    continue;
                }
                let on = app.sim.opened.project.board;
                let ghost = Ghost::on(on, part.kind, &part.legs, true, &[]);
                let bodies = app.sim.scene.bodies.iter().enumerate();
                let others = bodies.filter(|(other, _)| *other != n).map(|(_, b)| b);
                assert!(!ghost.is_inside(others), "{name}: {}", part.id);
            }
            let first = parts
                .iter()
                .position(|p| explain::reading(p.kind).is_some());
            picture(&mut harness, &format!("example-{name}.png"));
            if let Some(first) = first {
                harness.state_mut().asked = Some(Thing::Part(first));
                harness.run_steps(3);
                picture(&mut harness, &format!("example-{name}-sensor.png"));
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_display_shows_what_the_program_writes() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "thermometer.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(1360.0, 860.0))
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| App::new(cc, Opened { project, program }).unwrap());
        harness.run_steps(30);
        let app = harness.state();
        assert_eq!(app.sim.error, None);
        let parts = &app.sim.opened.project.parts;
        let lcd = parts
            .iter()
            .position(|p| p.kind == Kind::ours("lcd"))
            .unwrap();
        let [glass] = app.sim.screens()[..] else {
            panic!("one display");
        };
        // Lit, and with something on both lines.
        assert!(glass.is_lit);
        assert!(glass.dark[..20].iter().any(|word| *word != 0));
        assert!(glass.dark[20..].iter().any(|word| *word != 0));
        picture(&mut harness, "display.png");

        // Asked about, it tells what is written on it in words.
        harness.state_mut().asked = Some(Thing::Part(lcd));
        harness.run_steps(3);
        let first = tr("First line", "Primeira linha");
        assert!(harness.query_all_by_label(first).next().is_some());
        let lines = harness.state().sim.built.screen(lcd).unwrap().lines();
        assert_eq!(lines[0].trim(), "\u{fffd}  23.0°C");
        let written = explain::written(&lines[0]);
        assert_eq!(written, "“   ▯  23.0°C”");
        assert!(harness.query_all_by_label(&written).next().is_some());
        picture(&mut harness, "display-asked.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_two_buzzers_are_told_apart_and_the_passive_one_tells_its_note() {
        let project = r##"{
            "format": 1, "name": "Buzzers", "license": "CERN-OHL-P-2.0", "author": "Test",
            "firmware": "melody.hex",
            "parts": [
                {"id": "R1", "kind": "resistor", "ohms": 100, "legs": ["f10", "e10"]},
                {"id": "B1", "kind": "passive_buzzer", "legs": ["c10", "c13"]},
                {"id": "B2", "kind": "buzzer", "legs": ["c20", "c23"]}
            ],
            "wires": [
                {"from": "D9", "to": "j10", "color": "#e0a526"},
                {"from": "GND", "to": "a13", "color": "#2b2d31"},
                {"from": "5V", "to": "a20", "color": "#d83a34"},
                {"from": "GND2", "to": "a23", "color": "#2b2d31"}
            ]
        }"##;
        let project = Project::read(project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(1360.0, 860.0))
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| App::new(cc, Opened { project, program }).unwrap());
        // On any computer it gets as far in the tune, and not to a rest.
        harness.state_mut().sim.budget = f64::INFINITY;
        harness.run_steps(8);
        assert_eq!(harness.state().sim.error, None);
        assert_eq!(harness.state().sim.voices().len(), 2);

        // From close: the passive one has the green of its board around its
        // foot, and rings go out from both while they sound.
        let (passive, active) = (
            harness.state().sim.scene.bodies[1],
            harness.state().sim.scene.bodies[2],
        );
        let mut camera = harness.state().camera.unwrap();
        camera.target = (passive.min + active.max) / 2.0;
        (camera.yaw, camera.pitch, camera.distance) = (0.3, 0.5, 80.0);
        harness.state_mut().camera = Some(camera);
        harness.state_mut().asked = Some(Thing::Part(1));
        harness.run_steps(3);
        assert!(harness.query_all_by_label("330 Hz").next().is_some());
        picture(&mut harness, "buzzers.png");

        // Both are heard, each at its note, until the sound is turned off.
        let heard = |harness: &Harness<'_, App>| {
            let playing = harness.state().speaker.playing();
            playing.iter().map(|voice| voice.hertz).collect::<Vec<_>>()
        };
        assert!(!harness.state().muted);
        let both = heard(&harness);
        assert!((both[0] - 329.7).abs() < 0.1, "{both:?}");
        assert_eq!(both[1..], [2_300.0]);
        harness
            .get_by_label(tr("Turn the sound off", "Desligar o som"))
            .click();
        harness.run_steps(3);
        assert!(harness.state().muted);
        assert_eq!(heard(&harness), [0.0_f32; 0]);
        picture(&mut harness, "buzzers-muted.png");
        harness
            .get_by_label(tr("Turn the sound on", "Ligar o som"))
            .click();
        harness.run_steps(3);
        assert_eq!(heard(&harness).len(), 2);
        // Time that stands still makes no sound.
        harness.state_mut().sim.running = false;
        harness.run_steps(2);
        assert_eq!(heard(&harness), [0.0_f32; 0]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_strip_lies_on_the_desk_and_each_light_shines_in_its_color() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "rainbow.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(1360.0, 860.0))
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| App::new(cc, Opened { project, program }).unwrap());
        harness.run_steps(8);
        picture(&mut harness, "strip.png");
        let parts = &harness.state().sim.opened.project.parts;
        let strip = parts.iter().position(|p| p.id == "PX1").unwrap();
        let app = harness.state();
        assert_eq!(app.sim.error, None);
        // Every light is on, and none of them in the color of another.
        let lamps = &app.sim.scene.lamp_of[strip];
        let shine: Vec<[bool; 3]> = lamps
            .chunks(3)
            .map(|light| [0, 1, 2].map(|color| app.sim.lamps[light[color]] > 0.05))
            .collect();
        assert!(shine.iter().all(|light| light.contains(&true)), "{shine:?}");
        assert!(shine.contains(&[true, true, false]), "{shine:?}");
        assert!(shine.contains(&[false, true, true]), "{shine:?}");
        assert!(shine.contains(&[true, false, true]), "{shine:?}");

        // From close, with what it shows now told beside it.
        let body = app.sim.scene.bodies[strip];
        let mut camera = app.camera.unwrap();
        camera.target = (body.min + body.max) / 2.0;
        (camera.yaw, camera.pitch, camera.distance) = (0.0, 0.8, 80.0);
        harness.state_mut().camera = Some(camera);
        harness.state_mut().asked = Some(Thing::Part(strip));
        harness.run_steps(3);
        for said in [tr("Lights on", "Luzes acesas"), tr("Light 8", "Luz 8")] {
            assert!(harness.query_all_by_label(said).next().is_some(), "{said}");
        }
        let all = format!("8 {} 8", tr("of", "de"));
        assert!(harness.query_all_by_label(&all).next().is_some());
        picture(&mut harness, "strip-close.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_person_presses_the_keys_of_a_keypad_one_by_one() {
        let size = vec2(1360.0, 860.0);
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "safe.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut harness = Harness::builder()
            .with_size(size)
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| App::new(cc, Opened { project, program }).unwrap());
        harness.run_steps(6);
        picture(&mut harness, "keypad.png");
        let parts = &harness.state().sim.opened.project.parts;
        let keypad = parts.iter().position(|p| p.id == "KP1").unwrap();

        // Nearer, to see what is printed on each key.
        let body = harness.state().sim.scene.bodies[keypad];
        let mut camera = harness.state().camera.unwrap();
        camera.target = (body.min + body.max) / 2.0;
        (camera.yaw, camera.pitch, camera.distance) = (0.0, 0.95, 170.0);
        harness.state_mut().camera = Some(camera);
        harness.run_steps(3);
        let printed = &Kind::ours("keypad").package().keys;
        // Where a key is in the window: they are 15.5 mm apart across, and
        // 16 mm along, around a point 1 mm before the middle of the sheet.
        let on = |name: char, aside: f32| {
            let key = printed.named(&name.to_string()).unwrap();
            #[allow(clippy::cast_precision_loss)]
            let (row, column) = ((key / 4) as f32, (key % 4) as f32);
            let mut at = (body.min + body.max) / 2.0;
            at.x += (column - 1.5) * 15.5 + aside;
            (at.y, at.z) = (body.max.y, body.max.z - 37.0 + (row - 1.5) * 16.0);
            let at = camera.project(at, size.x / size.y).unwrap();
            pos2(at.x * size.x, at.y * size.y)
        };
        let held = |harness: &Harness<'static, App>| {
            let keys = harness.state().sim.built.keys(keypad).unwrap();
            let names = keys.held().map(|key| printed.names[key].as_str());
            names.collect::<String>()
        };
        let lit = |harness: &Harness<'static, App>| {
            let lamps = &harness.state().sim.lamps;
            [lamps[1] > 0.3, lamps[2] > 0.3]
        };

        // A finger down on a key holds that one and no other, for as long
        // as it is there.
        for name in "123".chars() {
            let at = on(name, 0.0);
            harness.hover_at(at);
            harness.drag_at(at);
            harness.run_steps(6);
            assert_eq!(harness.state().held, Some(keypad));
            assert_eq!(held(&harness), name.to_string());
            harness.drop_at(at);
            harness.run_steps(4);
            assert_eq!(held(&harness), "");
        }
        assert_eq!(harness.state().sim.heard.said(), "123");
        assert_eq!(lit(&harness), [false, false]);
        let at = on('4', 0.0);
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(6);
        // The fourth is right: it opens, with the key still down.
        assert_eq!(held(&harness), "4");
        assert_eq!(harness.state().sim.heard.said(), "1234");
        assert_eq!(lit(&harness), [true, false]);
        let now = tr("Keys held", "Teclas apertadas");
        assert!(harness.query_all_by_label(now).next().is_some());
        picture(&mut harness, "keypad-held.png");
        harness.drop_at(at);
        harness.run_steps(4);

        // Between two keys there is nothing to press.
        let at = on('5', 7.75);
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(4);
        assert_eq!((harness.state().held, held(&harness).as_str()), (None, ""));
        harness.drop_at(at);
        harness.run_steps(2);
        assert_eq!(harness.state().sim.error, None);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_person_turns_the_knob_by_clicks_and_presses_it_on_the_bench() {
        let size = vec2(1360.0, 860.0);
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "volume.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut harness = Harness::builder()
            .with_size(size)
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| App::new(cc, Opened { project, program }).unwrap());
        harness.run_steps(6);
        let parts = &harness.state().sim.opened.project.parts;
        let knob = parts.iter().position(|p| p.id == "ENC1").unwrap();
        let lit = |harness: &Harness<'static, App>| {
            let lamps = &harness.state().sim.lamps;
            lamps.iter().filter(|lamp| **lamp > 0.3).count()
        };
        assert_eq!(lit(&harness), 0);
        picture(&mut harness, "knob.png");

        // Asked about, it has a button for a click each way.
        harness.state_mut().asked = Some(Thing::Part(knob));
        harness.run_steps(3);
        for _ in 0..3 {
            harness.get_by_label(tr("+ 1 click", "+ 1 clique")).click();
            harness.run_steps(3);
        }
        harness.run_steps(6);
        let turned = Kind::ours("encoder").with("position", 3.0);
        assert_eq!(harness.state().sim.opened.project.parts[knob].kind, turned);
        assert_eq!(lit(&harness), 3);
        assert!(harness.query_all_by_label("+3").next().is_some());
        harness.get_by_label(tr("− 1 click", "− 1 clique")).click();
        harness.run_steps(8);
        assert_eq!(lit(&harness), 2);

        // From close and from beside, its line shows where it is turned to.
        let body = harness.state().sim.scene.bodies[knob];
        let mut camera = harness.state().camera.unwrap();
        camera.target = (body.min + body.max) / 2.0;
        (camera.yaw, camera.pitch, camera.distance) = (0.5, 0.75, 110.0);
        harness.state_mut().camera = Some(camera);
        harness.run_steps(3);
        picture(&mut harness, "knob-close.png");

        // A hand held down on it presses its button, for as long as it is
        // there: the knob goes down, and the level to nothing.
        let mut top = (body.min + body.max) / 2.0;
        (top.y, top.z) = (body.max.y - 1.0, body.max.z - 10.5);
        let at = camera.project(top, size.x / size.y).unwrap();
        let at = pos2(at.x * size.x, at.y * size.y);
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(6);
        assert_eq!(harness.state().held, Some(knob));
        assert!(harness.state().sim.is_held(knob));
        assert_eq!(lit(&harness), 0);
        picture(&mut harness, "knob-pressed.png");
        harness.drop_at(at);
        harness.run_steps(4);
        assert_eq!(harness.state().held, None);
        assert!(!harness.state().sim.is_held(knob));
        assert_eq!(harness.state().sim.error, None);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_sensors_of_the_air_stand_on_the_breadboard_and_tell_what_they_read() {
        let project = r##"{
            "format": 1, "name": "Air", "license": "CERN-OHL-P-2.0", "author": "Test",
            "firmware": "weather.hex",
            "parts": [
                {"id": "U1", "kind": "dht11", "celsius": 24, "humidity": 50,
                 "legs": ["c10", "c11", "c12", "c13"]},
                {"id": "R1", "kind": "resistor", "ohms": 10000, "legs": ["e11", "e15"]},
                {"id": "U2", "kind": "dht22", "celsius": -3.5, "humidity": 71.2,
                 "legs": ["c21", "c22", "c23", "c24"]}
            ],
            "wires": [
                {"from": "D2", "to": "a11", "color": "#e0a526"},
                {"from": "a10", "to": "B+10", "color": "#d83a34"},
                {"from": "a13", "to": "B-13", "color": "#2b2d31"},
                {"from": "a15", "to": "B+15", "color": "#d83a34"},
                {"from": "a21", "to": "B+21", "color": "#d83a34"},
                {"from": "a24", "to": "B-24", "color": "#2b2d31"},
                {"from": "GND", "to": "B-1", "color": "#2b2d31"},
                {"from": "5V", "to": "B+2", "color": "#d83a34"}
            ]
        }"##;
        let project = Project::read(project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(1360.0, 860.0))
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| App::new(cc, Opened { project, program }).unwrap());
        // The program waits a second, asks, and says what it was told.
        harness.run_steps(80);
        let app = harness.state();
        assert_eq!(app.sim.error, None);
        assert_eq!(app.sim.heard.said().trim(), "24 C, 50 %");
        picture(&mut harness, "air.png");

        // From close, the blue one and the white one are told apart.
        let (blue, white) = (
            harness.state().sim.scene.bodies[0],
            harness.state().sim.scene.bodies[2],
        );
        let mut camera = harness.state().camera.unwrap();
        camera.target = (blue.min + white.max) / 2.0;
        (camera.yaw, camera.pitch, camera.distance) = (0.25, 0.45, 95.0);
        harness.state_mut().camera = Some(camera);
        harness.run_steps(3);
        picture(&mut harness, "air-close.png");

        // Asked about, each tells what it would answer: the white one in
        // tenths, and below zero.
        harness.state_mut().asked = Some(Thing::Part(2));
        harness.run_steps(3);
        assert!(
            harness
                .query_all_by_label("-3.5 °C, 71.2%")
                .next()
                .is_some()
        );
        picture(&mut harness, "air-asked.png");
        harness.state_mut().asked = Some(Thing::Part(0));
        harness.run_steps(3);
        assert!(harness.query_all_by_label("24 °C, 50%").next().is_some());
        let answers = tr("Answers given", "Respostas dadas");
        assert!(harness.query_all_by_label(answers).next().is_some());
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_display_of_dots_shows_what_the_program_draws() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "plotter.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(1360.0, 860.0))
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| App::new(cc, Opened { project, program }).unwrap());
        harness.run_steps(40);
        let app = harness.state();
        assert_eq!(app.sim.error, None);
        let parts = &app.sim.opened.project.parts;
        let oled = parts
            .iter()
            .position(|p| p.kind == Kind::ours("oled"))
            .unwrap();
        let [glass] = app.sim.panels()[..] else {
            panic!("one display");
        };
        // On, with letters in its top band and a line under them.
        assert!(glass.level > 0.5);
        assert!(glass.lit[..32].iter().any(|word| *word != 0));
        assert!(glass.lit[64..].iter().any(|word| *word != 0));
        picture(&mut harness, "oled.png");

        // From close and above, what it says can be read.
        let body = harness.state().sim.scene.bodies[oled];
        let mut camera = harness.state().camera.unwrap();
        camera.target = (body.min + body.max) / 2.0;
        (camera.yaw, camera.pitch, camera.distance) = (0.0, 1.25, 62.0);
        harness.state_mut().camera = Some(camera);
        harness.run_steps(3);
        picture(&mut harness, "oled-close.png");

        // Asked about, it tells how much of it is lit.
        harness.state_mut().asked = Some(Thing::Part(oled));
        harness.run_steps(3);
        let lit = tr("Dots lit", "Pontos acesos");
        assert!(harness.query_all_by_label(lit).next().is_some());
        picture(&mut harness, "oled-asked.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn labels_and_current_can_be_hidden() {
        let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Dark);
        harness.run_steps(4);
        let labels = tr("Labels (L)", "Legendas (L)");
        harness.get_by_label(labels).click();
        harness.run_steps(2);
        assert!(!harness.state().shown.labels && harness.state().shown.current);
        picture(&mut harness, "no-labels.png");
        harness.key_press(egui::Key::E);
        harness.run_steps(2);
        assert!(!harness.state().shown.current);
        picture(&mut harness, "clean.png");
        harness.key_press(egui::Key::L);
        harness.key_press(egui::Key::E);
        harness.run_steps(2);
        assert!(harness.state().shown.labels && harness.state().shown.current);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn stored_energy_goes_in_and_comes_back() {
        let size = vec2(1360.0, 860.0);
        let stored = crate::EXAMPLES
            .iter()
            .find(|e| e.name[0] == "Stored energy")
            .unwrap();
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(2);
        let project = Project::read(stored.project).unwrap();
        harness.state_mut().swap(project);
        harness.run_steps(3);
        let at = place(&harness, Thing::Part(0), size);
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(10);
        picture(&mut harness, "filling.png");
        harness.run_steps(40);
        harness.drop_at(at);
        harness.run_steps(10);
        assert!(harness.state().sim.built.voltage(2) > 4.0);
        assert!(harness.state().sim.lamps[1] > 0.2);
        picture(&mut harness, "giving.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_stands_on_the_desk_makes_room_for_itself() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(2);
        harness
            .state_mut()
            .swap(Project::empty("Desk", "blink.hex"));
        harness.run_steps(2);
        let motion = Kind::ours("motion_sensor").with("moving", 0.0);
        // Plugged side by side: on the desk there is no room for that.
        for (kind, first, last) in [
            (Kind::ours("motor"), "c10", "c11"),
            (Kind::ours("servo"), "c12", "c14"),
            (motion, "c15", "c17"),
            (Kind::ours("servo"), "c18", "c20"),
        ] {
            let middle = at(&harness, first, size).lerp(at(&harness, last, size), 0.5);
            harness.state_mut().query = library::title(kind);
            harness.run_steps(3);
            let name = library::title(kind);
            let from = harness.get_by_label(&name).rect().center();
            drag(&mut harness, from, middle);
            picture(&mut harness, "desk-carry.png");
            harness.drop_at(middle);
            harness.run_steps(2);
            let project = &harness.state().sim.opened.project;
            assert_eq!(named(&project.parts.last().unwrap().legs)[0], first);
        }
        assert_eq!(harness.state().sim.opened.project.parts.len(), 4);
        harness.state_mut().asked = None;
        harness.run_steps(2);
        picture(&mut harness, "desk.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_circuit_can_be_built_with_no_breadboard() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(2);
        harness
            .state_mut()
            .swap(Project::empty("Loose", "blink.hex"));
        harness.run_steps(3);
        let label = tr("Remove the breadboard", "Tirar a protoboard");
        harness.get_by_label(label).click();
        harness.run_steps(3);
        assert!(!harness.state().sim.opened.project.breadboard);
        picture(&mut harness, "loose-empty.png");

        let on_desk = |harness: &Harness<'static, App>, x: f32, z: f32| {
            let camera = harness.state().camera.unwrap();
            let at = camera.project(glam::Vec3::new(x, 0.0, z), size.x / size.y);
            let at = at.unwrap();
            pos2(at.x * size.x, at.y * size.y)
        };
        let servo = library::title(Kind::ours("servo"));
        for (name, x, z) in [
            ("Resistor", 95.0, 10.0),
            ("LED", 125.0, 25.0),
            (servo.as_str(), 135.0, 80.0),
        ] {
            harness.state_mut().query = name.to_owned();
            harness.run_steps(3);
            let from = harness.get_by_label(name).rect().center();
            let to = on_desk(&harness, x, z);
            drag(&mut harness, from, to);
            picture(&mut harness, "loose-carry.png");
            harness.drop_at(to);
            harness.run_steps(2);
        }
        // From pin to leg, from leg to leg, and two on the same leg.
        for (from, to) in [
            ("D8", "~1"),
            ("~2", "~3"),
            ("~4", "GND"),
            ("5V", "~6"),
            ("~5", "GND3"),
            ("D9", "~7"),
        ] {
            let (from, to) = (at(&harness, from, size), at(&harness, to, size));
            drag(&mut harness, from, to);
            picture(&mut harness, "loose-wire.png");
            harness.drop_at(to);
            harness.run_steps(2);
        }
        assert_eq!(harness.state().sim.opened.project.wires.len(), 6);
        harness.state_mut().asked = None;
        harness.run_steps(8);
        assert!(harness.state().sim.wire_current(0) > 0.005);
        picture(&mut harness, "loose.png");

        // Moved, the part takes its wires along.
        let from = place(&harness, Thing::Part(1), size);
        let to = on_desk(&harness, 140.0, 5.0);
        drag(&mut harness, from, to);
        harness.drop_at(to);
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project.wires.len(), 6);
        picture(&mut harness, "loose-moved.png");

        // An LED straight into the board.
        harness.state_mut().query = "LED".to_owned();
        harness.run_steps(3);
        let from = harness.get_by_label("LED").rect().center();
        let to = at(&harness, "D12", size).lerp(at(&harness, "D13", size), 0.5);
        drag(&mut harness, from, to);
        harness.drop_at(to);
        harness.run_steps(2);
        let legs = named(&harness.state().sim.opened.project.parts[3].legs);
        assert_eq!(legs, ["D13", "D12"]);
        picture(&mut harness, "loose-pins.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_double_click_comes_close() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(3);
        let at = place(&harness, Thing::Tiny(3), size);
        for _ in 0..2 {
            harness.hover_at(at);
            harness.drag_at(at);
            harness.run_steps(1);
            harness.drop_at(at);
            harness.run_steps(1);
        }
        for _ in 0..12 {
            harness.run_steps(4);
        }
        let camera = harness.state().camera.unwrap();
        assert!(camera.distance < 40.0, "{camera:?}");
        picture(&mut harness, "close.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn an_example_opens_from_the_menu_and_the_crossing_runs() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(3);
        harness.get_by_label(tr("Examples", "Exemplos")).click();
        harness.run_steps(3);
        picture(&mut harness, "examples.png");
        let name = crate::EXAMPLES[0].name;
        harness.get_by_label(tr(name[0], name[1])).click();
        harness.run_steps(12);
        let app = harness.state();
        assert_eq!(app.sim.opened.project.firmware, "crossing.hex");
        assert_eq!(app.sim.error, None);
        assert!(app.sim.lamps.iter().filter(|l| **l > 0.3).count() >= 2);
        picture(&mut harness, "crossing.png");
        // From behind and close, the pins still have names.
        let app = harness.state_mut();
        app.camera = Some(Camera {
            target: glam::Vec3::new(45.0, 8.0, 0.0),
            yaw: std::f32::consts::PI + 0.25,
            pitch: 0.55,
            distance: 95.0,
        });
        harness.run_steps(2);
        picture(&mut harness, "pins-behind.png");
    }
}
