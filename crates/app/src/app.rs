use eframe::{
    egui::{
        self, Align, Align2, Color32, CornerRadius, CursorIcon, Id, Layout, Pos2, Rect, Response,
        Sense, Shape, Stroke, StrokeKind, TextureId, Ui, Vec2, pos2, vec2,
    },
    egui_wgpu::RenderState,
    wgpu,
};
use protobench_project::{Along, Kind, LedColor, Link, Terminal};
use protobench_view::{Camera, Frame, Look, Renderer, Scene, Thing};

use crate::{
    Opened, explain,
    sim::{GAP, STILL, Sim},
    text::{describe, quantity, tr},
    theme::{self, Tokens},
};

/// Between the cards and the edge of the window.
const EDGE: f32 = 16.0;
/// Narrower than this, the measurements go below instead of beside.
const NARROW: f32 = 760.0;
/// How much of the past the scope shows, in steps of a millisecond.
const SCOPE: usize = 2_000;

/// The window.
pub struct App {
    sim: Sim,
    gpu: RenderState,
    renderer: Renderer,
    picture: Option<TextureId>,
    camera: Option<Camera>,
    /// The part on the scope.
    chosen: usize,
    /// What is being explained.
    asked: Option<Thing>,
    /// What is under the pointer.
    pointed: Option<Thing>,
    /// The part being held down.
    held: Option<usize>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").finish_non_exhaustive()
    }
}

impl App {
    /// A window on a project.
    pub fn new(cc: &eframe::CreationContext<'_>, opened: Opened) -> Result<Self, String> {
        let gpu = cc.wgpu_render_state.clone();
        let gpu = gpu.ok_or("the window has no graphics device")?;
        theme::apply(&cc.egui_ctx);
        let sim = Sim::new(opened)?;
        let renderer = Renderer::new(&gpu.device, &gpu.queue, &sim.scene);
        let parts = &sim.opened.project.parts;
        let led = parts
            .iter()
            .position(|p| matches!(p.kind, Kind::Led { .. }));
        Ok(Self {
            chosen: led.unwrap_or(0),
            sim,
            gpu,
            renderer,
            picture: None,
            camera: None,
            asked: None,
            pointed: None,
            held: None,
        })
    }

    /// The bench itself, filling the window.
    fn bench(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let response = ui.interact(rect, Id::unique("bench"), Sense::click_and_drag());
        let aspect = rect.width() / rect.height().max(1.0);
        let camera = self.camera.get_or_insert_with(|| {
            let mut camera = Camera::whole(aspect);
            if rect.width() >= NARROW {
                // Clear of the measurements, on the right.
                camera.target.x += 14.0;
                camera.zoom(0.88);
            }
            camera
        });

        let flat = |at: Pos2| {
            let at = (at - rect.min) / rect.size();
            glam::Vec2::new(at.x, at.y)
        };
        let under = |at: Pos2| {
            let picked = self.sim.scene.pick(&camera.ray(flat(at), aspect));
            picked.map(|(thing, _)| thing)
        };
        self.pointed = response.hover_pos().and_then(under);
        let origin = ui.input(|i| i.pointer.press_origin());
        let down = response.is_pointer_button_down_on();
        if !down {
            self.held = None;
        } else if self.held.is_none() && ui.input(|i| i.pointer.any_pressed()) {
            self.held = origin.and_then(under).and_then(|thing| match thing {
                Thing::Part(part) if self.sim.is_button(part) => Some(part),
                _ => None,
            });
        }
        let clicked = response.clicked() || self.held.is_some();
        if clicked {
            // A click on the empty desk asks nothing.
            self.asked = self.held.map(Thing::Part).or(self.pointed);
            if let Some(Thing::Part(part)) = self.asked {
                self.chosen = part;
            }
        }

        if self.held.is_none() {
            let drag = response.drag_delta();
            let drag = glam::Vec2::new(drag.x, drag.y);
            let slide = ui.input(|i| i.modifiers.shift)
                || !response.dragged_by(egui::PointerButton::Primary);
            if response.dragged() && slide {
                camera.pan(drag, rect.height());
            } else if response.dragged() {
                camera.orbit(drag);
            }
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            camera.zoom((scroll * 0.0025).exp() * pinch);
        }
        if self.pointed.is_some() && !response.dragged() {
            ui.set_cursor_icon(CursorIcon::PointingHand);
        }

        let scale = ui.pixels_per_point();
        // A window is a few thousand pixels wide at most, and never negative.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let side = |points: f32| (points * scale).round().clamp(1.0, 8_192.0) as u32;
        let look = if ui.visuals().dark_mode {
            Look::Night
        } else {
            Look::Day
        };
        let camera = *camera;
        let circuit = self.circuit();
        let focus = self.focus(circuit.as_deref());
        let frame = Frame {
            focus: &focus,
            camera: &camera,
            look,
            lamps: &self.sim.lamps,
            pressed: &self.sim.pressed,
        };
        let size = (side(rect.width()), side(rect.height()));
        let RenderState { device, queue, .. } = &self.gpu;
        let (view, fresh) = self.renderer.draw(device, queue, size, &frame);
        let mut shown = self.gpu.renderer.write();
        let filter = wgpu::FilterMode::Linear;
        let picture = match self.picture {
            Some(id) => {
                if fresh {
                    shown.update_egui_texture_from_wgpu_texture(device, view, filter, id);
                }
                id
            }
            None => shown.register_native_texture(device, view, filter),
        };
        self.picture = Some(picture);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(picture, rect, whole, Color32::WHITE);
        drop(shown);

        let t = theme::of(ui);
        self.current(ui, circuit.as_deref());
        self.tags(ui, circuit.as_deref());
        // What fades around it already says what a circuit is.
        if let Some(thing) = self.asked.filter(|_| circuit.is_none()) {
            self.outline(ui, thing, Stroke::new(1.8, t.accent));
        }
        let Some(thing) = self.pointed.filter(|_| !response.dragged()) else {
            return;
        };
        if self.asked != Some(thing) {
            self.outline(ui, thing, Stroke::new(1.2, t.accent.gamma_multiply(0.6)));
        }
        if let Some(at) = response.hover_pos().filter(|_| self.held.is_none()) {
            // What it is called, beside the pointer.
            let name = explain::name(thing, &self.sim);
            let font = egui::FontId::proportional(12.5);
            let text = ui.painter().layout_no_wrap(name, font, t.ink);
            let size = text.size() + vec2(18.0, 10.0);
            let mut corner = at + vec2(16.0, 18.0);
            corner.x = corner.x.min(rect.right() - size.x - 8.0);
            let label = Rect::from_min_size(corner, size);
            ui.painter().rect(
                label,
                7.0,
                t.surface,
                Stroke::new(1.0, t.rule_strong),
                StrokeKind::Inside,
            );
            ui.painter().galley(corner + vec2(9.0, 5.0), text, t.ink);
        }
    }

    /// Which stretches the circuit being asked about goes along.
    fn circuit(&self) -> Option<Vec<bool>> {
        let (at, terminal) = explain::entry(self.asked?, &self.sim)?;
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

    /// The way along a stretch, over the desk.
    fn stretch(&self, link: &Link) -> Vec<glam::Vec3> {
        let scene = &self.sim.scene;
        let path = match link.along {
            Along::Wire(n) => scene.wire_path(n).unwrap_or_default().to_vec(),
            Along::Part(n) => scene.part_path(n).unwrap_or_default().to_vec(),
            Along::Strip => Vec::new(),
        };
        let lift = glam::Vec3::Y * 0.2;
        let mut whole = vec![Scene::place(link.from) + lift];
        whole.extend(path);
        whole.push(Scene::place(link.to) + lift);
        whole
    }

    /// Where a point of the desk is in the window, and how many points a
    /// millimeter is there.
    fn projection(&self, rect: Rect) -> impl Fn(glam::Vec3) -> Option<(Pos2, f32)> + use<> {
        let camera = self.camera.unwrap_or_else(|| Camera::whole(1.0));
        let aspect = rect.width() / rect.height().max(1.0);
        move |point| {
            let at = camera.project(point, aspect)?;
            let above = camera.project(point + glam::Vec3::X, aspect)?;
            let beside = camera.project(point + glam::Vec3::Z, aspect)?;
            let size = glam::Vec2::new(rect.width(), rect.height());
            let scale = ((above - at) * size).length();
            let scale = scale.max(((beside - at) * size).length());
            Some((rect.min + vec2(at.x, at.y) * rect.size(), scale))
        }
    }

    /// Current moving along everything it goes through: wires, parts, and the
    /// metal under the breadboard that nobody sees.
    fn current(&self, ui: &Ui, circuit: Option<&[bool]>) {
        let t = theme::of(ui);
        let painter = ui.painter();
        let project = self.projection(ui.max_rect());
        for (n, link) in self.sim.paths.links().iter().enumerate() {
            let on = circuit.map(|c| c[n]);
            if on == Some(false) {
                continue;
            }
            let path = self.stretch(link);
            if link.along == Along::Strip {
                // The joint under the plastic, always there to be seen.
                let ends: Vec<_> = path.iter().filter_map(|p| project(*p)).collect();
                if let [first, .., last] = ends[..] {
                    let strength = if on.is_some() { 0.75 } else { 0.4 };
                    let wide = first.1 * 1.1;
                    let stroke = Stroke::new(wide, t.accent.gamma_multiply(strength));
                    painter.line_segment([first.0, last.0], stroke);
                }
            }
            if self.sim.flow[n].abs() < STILL {
                continue;
            }
            // The first dot is as far in as the current has moved.
            let mut next = self.sim.moved[n];
            for pair in path.windows(2) {
                let length = pair[0].distance(pair[1]);
                while next < length {
                    let at = pair[0].lerp(pair[1], next / length);
                    if let Some((at, scale)) = project(at) {
                        let radius = (scale * 0.55).clamp(1.4, 7.0);
                        let rim = Color32::from_black_alpha(150);
                        painter.circle_filled(at, radius * 1.35, rim);
                        let spark = Color32::from_rgb(255, 238, 150);
                        painter.circle_filled(at, radius, spark);
                    }
                    next += GAP;
                }
                next -= length;
            }
        }
    }

    /// What each long wire is for, written on it.
    fn tags(&self, ui: &Ui, circuit: Option<&[bool]>) {
        let t = theme::of(ui);
        let rect = ui.max_rect();
        let project = self.projection(rect);
        let mut taken: Vec<Rect> = Vec::new();
        for (n, link) in self.sim.paths.links().iter().enumerate() {
            let Along::Wire(wire) = link.along else {
                continue;
            };
            if circuit.is_some_and(|c| !c[n]) {
                continue;
            }
            let path = self.sim.scene.wire_path(wire).unwrap_or_default();
            let length: f32 = path.windows(2).map(|p| p[0].distance(p[1])).sum();
            // On a short one the text would hide what it is about.
            let Some(text) = explain::tag(wire, &self.sim).filter(|_| length > 30.0) else {
                continue;
            };
            let font = egui::FontId::proportional(if rect.width() < NARROW { 10.5 } else { 12.0 });
            let text = ui.painter().layout_no_wrap(text, font, t.ink);
            let size = text.size() + vec2(14.0, 6.0);
            // In the middle, or as near to it as there is room.
            let spot = [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8]
                .into_iter()
                .find_map(|part| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        clippy::cast_precision_loss
                    )]
                    let at = path[(path.len() as f32 * part) as usize];
                    let label = Rect::from_center_size(project(at)?.0, size);
                    let free = taken
                        .iter()
                        .all(|other| !other.expand(3.0).intersects(label));
                    (free && rect.contains_rect(label)).then_some(label)
                });
            let Some(label) = spot else { continue };
            taken.push(label);
            let color = match self.sim.paths.pin(link.from) {
                Some(Terminal::Ground) => t.ink_dim,
                Some(Terminal::Five) => Color32::from_rgb(216, 58, 52),
                _ => {
                    let color = &self.sim.opened.project.wires[wire].color;
                    Color32::from_hex(color).unwrap_or(t.ink_dim)
                }
            };
            let round = size.y / 2.0;
            ui.painter().rect(
                label,
                round,
                t.surface,
                Stroke::new(1.6, color),
                StrokeKind::Inside,
            );
            ui.painter().galley(label.min + vec2(7.0, 3.0), text, t.ink);
        }
    }

    /// Draws around something on the bench.
    fn outline(&self, ui: &Ui, thing: Thing, stroke: Stroke) {
        let rect = ui.max_rect();
        let aspect = rect.width() / rect.height().max(1.0);
        let Some(camera) = &self.camera else {
            return;
        };
        let project = |point: glam::Vec3| {
            let at = camera.project(point, aspect)?;
            Some(rect.min + vec2(at.x, at.y) * rect.size())
        };
        let painter = ui.painter();
        if let Thing::Wire(wire) = thing {
            let path = self.sim.scene.wire_path(wire).unwrap_or_default();
            let curve: Vec<Pos2> = path.iter().copied().filter_map(project).collect();
            let wide = Stroke::new(stroke.width + 1.5, stroke.color);
            painter.add(Shape::line(curve, wide));
            return;
        }
        let Some(body) = self.sim.scene.body(thing) else {
            return;
        };
        let corner = |n: u8| {
            let pick = |bit: u8, low: f32, high: f32| if n >> bit & 1 == 0 { low } else { high };
            project(glam::Vec3::new(
                pick(0, body.min.x, body.max.x),
                pick(1, body.min.y, body.max.y),
                pick(2, body.min.z, body.max.z),
            ))
        };
        for from in 0..8_u8 {
            for bit in 0..3 {
                let to = from | 1 << bit;
                if to != from
                    && let (Some(a), Some(b)) = (corner(from), corner(to))
                {
                    painter.line_segment([a, b], stroke);
                }
            }
        }
    }

    /// What was clicked: what it is, what it does and what goes on in it.
    fn explanation(&mut self, ui: &mut Ui, thing: Thing) {
        let t = theme::of(ui);
        let explained = explain::explain(thing, &self.sim);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&explained.name).heading().color(t.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = tr("Close", "Fechar");
                let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                let ink = if response.hovered() {
                    t.ink
                } else {
                    t.ink_faint
                };
                for way in [-1.0, 1.0] {
                    let arm = vec2(4.5, 4.5 * way);
                    let ends = [rect.center() - arm, rect.center() + arm];
                    ui.painter().line_segment(ends, Stroke::new(1.6, ink));
                }
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                if response.on_hover_text(name).clicked() {
                    self.asked = None;
                }
            });
        });
        ui.add_space(2.0);
        ui.label(egui::RichText::new(&explained.about).color(t.ink_dim));
        if explained.drawn_only {
            ui.add_space(4.0);
            let note = tr(
                "Only drawn for now, not simulated.",
                "Por enquanto só desenho, não é simulado.",
            );
            ui.label(egui::RichText::new(note).small().color(t.ink_faint));
        }
        if let Some(way) = &explained.way {
            ui.add_space(8.0);
            ui.label(theme::note(t, tr("The circuit", "O circuito")));
            ui.label(egui::RichText::new(way).strong().color(t.accent));
        }
        if !explained.now.is_empty() {
            ui.add_space(8.0);
            ui.label(theme::note(t, tr("Right now", "Agora")));
            for (name, value) in &explained.now {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(*name).color(t.ink_dim));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(theme::figure(value, 13.0, t.ink));
                    });
                });
            }
        }
    }

    /// Run, pause, start over, and how fast.
    fn transport(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let running = self.sim.running && self.sim.error.is_none();
            let name = if running {
                tr("Pause", "Pausar")
            } else {
                tr("Run", "Rodar")
            };
            let button = round_button(ui, name, true, |painter, rect, ink| {
                if running {
                    for side in [-3.6, 3.6] {
                        let bar = Rect::from_center_size(
                            rect.center() + vec2(side, 0.0),
                            vec2(3.4, 12.0),
                        );
                        painter.rect_filled(bar, 1.0, ink);
                    }
                } else {
                    let c = rect.center() + vec2(1.2, 0.0);
                    let corners = vec![
                        c + vec2(-5.0, -6.5),
                        c + vec2(6.5, 0.0),
                        c + vec2(-5.0, 6.5),
                    ];
                    painter.add(Shape::convex_polygon(corners, ink, Stroke::NONE));
                }
            });
            if button.clicked() {
                self.sim.running = !self.sim.running;
            }
            let button = round_button(
                ui,
                tr("Start over", "Recomeçar"),
                false,
                |painter, rect, ink| {
                    let c = rect.center();
                    let arc = (0..=20_u8).map(|n| {
                        let angle = -0.9 + f32::from(n) / 20.0 * 5.0;
                        c + vec2(angle.cos(), angle.sin()) * 5.6
                    });
                    painter.add(Shape::line(arc.collect(), Stroke::new(1.7, ink)));
                    let tip = c + vec2((-0.9_f32).cos(), (-0.9_f32).sin()) * 5.6;
                    let head = vec![
                        tip + vec2(-4.6, 0.6),
                        tip + vec2(1.6, 2.0),
                        tip + vec2(0.9, -4.4),
                    ];
                    painter.add(Shape::convex_polygon(head, ink, Stroke::NONE));
                },
            );
            if button.clicked() {
                self.sim.restart();
            }

            ui.add_space(6.0);
            let clock = format!("{:8.3} s", self.sim.seconds());
            ui.label(theme::figure(clock, 15.0, t.ink));
            ui.add_space(6.0);

            for (speed, name) in [(0.01, "1/100×"), (0.1, "1/10×"), (1.0, "1×")] {
                let on = (self.sim.speed - speed).abs() < 1e-9;
                if choice(ui, name, on).clicked() {
                    self.sim.speed = speed;
                }
            }
        });
    }

    fn measurements(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.label(theme::note(t, tr("Measurements", "Medidas")));
        ui.add_space(4.0);
        let bench = &self.sim.built.bench;
        for (index, (part, id)) in self
            .sim
            .opened
            .project
            .parts
            .iter()
            .zip(&self.sim.built.parts)
            .enumerate()
        {
            let current = bench.part_current(*id).map_or(0.0, |i| i.0);
            let volts = bench.part_voltage(*id).map_or(0.0, |v| v.0);
            let on = index == self.chosen;
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
            let fill = if on {
                t.accent_soft
            } else if response.hovered() || self.pointed == Some(Thing::Part(index)) {
                t.raised
            } else {
                Color32::TRANSPARENT
            };
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 8.0, fill);
            let left = rect.left_center() + vec2(12.0, 0.0);
            painter.circle_filled(left + vec2(4.0, 0.0), 4.0, swatch(part.kind, t));
            let text = left + vec2(18.0, 0.0);
            let body = egui::FontId::proportional(13.5);
            let small = egui::FontId::proportional(11.5);
            painter.text(
                text - vec2(0.0, 1.0),
                Align2::LEFT_BOTTOM,
                &part.id,
                body,
                t.ink,
            );
            painter.text(
                text + vec2(0.0, 2.0),
                Align2::LEFT_TOP,
                describe(part.kind),
                small.clone(),
                t.ink_dim,
            );
            let right = rect.right_center() - vec2(12.0, 0.0);
            let figures = egui::FontId::monospace(14.0);
            painter.text(
                right - vec2(0.0, 1.0),
                Align2::RIGHT_BOTTOM,
                quantity(current, "A"),
                figures,
                t.ink,
            );
            let other = format!(
                "{}  {}",
                quantity(volts, "V"),
                quantity(volts * current, "W")
            );
            let font = egui::FontId::monospace(10.5);
            painter.text(
                right + vec2(0.0, 2.0),
                Align2::RIGHT_TOP,
                other,
                font,
                t.ink_dim,
            );
            response
                .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &part.id));
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.chosen = index;
                self.asked = Some(Thing::Part(index));
            }
        }
    }

    /// The chosen part in one line, where there is no room for all.
    fn reading(&self, ui: &mut Ui) {
        let t = theme::of(ui);
        let part = self.sim.opened.project.parts.get(self.chosen);
        let (Some(part), Some(id)) = (part, self.sim.built.parts.get(self.chosen)) else {
            return;
        };
        let bench = &self.sim.built.bench;
        let current = bench.part_current(*id).map_or(0.0, |i| i.0);
        let volts = bench.part_voltage(*id).map_or(0.0, |v| v.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&part.id).strong());
            ui.label(theme::figure(quantity(current, "A"), 14.0, t.ink));
            ui.label(theme::figure(quantity(volts, "V"), 14.0, t.ink_dim));
        });
    }

    /// The current through the chosen part, over the last two seconds.
    fn scope(&self, ui: &mut Ui, height: f32) {
        let t = theme::of(ui);
        let Some(part) = self.sim.opened.project.parts.get(self.chosen) else {
            return;
        };
        let trace = &self.sim.traces[self.chosen];
        let top = trace.iter().fold(0.0_f32, |top, i| top.max(i.abs()));
        // The next of 1, 2, 5, 10… above what it reached.
        let ceiling = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0]
            .into_iter()
            .find(|c| *c >= top * 1.05)
            .unwrap_or(top * 1.05);
        ui.horizontal(|ui| {
            let name = format!("{} {}", tr("Current in", "Corrente em"), part.id);
            ui.label(theme::note(t, &name));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::unit(t, &format!("{ceiling} mA")));
            });
        });
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8.0, t.inset);
        let plot = rect.shrink2(vec2(0.0, 10.0));
        for line in 0..=4_u8 {
            let x = plot.left() + plot.width() * f32::from(line) / 4.0;
            painter.vline(x, rect.y_range(), Stroke::new(1.0, t.rule));
        }
        let base = plot.bottom();
        painter.hline(rect.x_range(), base, Stroke::new(1.0, t.rule_strong));
        #[allow(clippy::cast_precision_loss)]
        let step = plot.width() / SCOPE as f32;
        let mut line: Vec<Pos2> = Vec::new();
        for (age, current) in trace.iter().rev().take(SCOPE).enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let x = plot.right() - age as f32 * step;
            let y = base - current.abs() / ceiling * plot.height();
            // Only corners: a flat stretch is two points, not hundreds.
            if let [.., a, b] = line[..]
                && (a.y - b.y).abs() < 0.05
                && (b.y - y).abs() < 0.05
            {
                line.pop();
            }
            line.push(pos2(x, y));
        }
        painter.add(Shape::line(line, Stroke::new(1.6, t.accent)));
        painter.rect_stroke(rect, 8.0, Stroke::new(1.0, t.rule), StrokeKind::Inside);
        ui.horizontal(|ui| {
            ui.label(theme::unit(t, "−2 s"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::unit(t, tr("now", "agora")));
            });
        });
    }

    fn title(&self, ui: &mut Ui) {
        let t = theme::of(ui);
        let project = &self.sim.opened.project;
        ui.label(egui::RichText::new(&project.name).heading().color(t.ink));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (rect, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 3.5, t.ok);
            let author = project.author.as_deref();
            let author = author.unwrap_or(tr("anonymous", "anônimo"));
            let open = tr("Open", "Aberto");
            let text = format!("{open} · {} · {author}", project.license.spdx());
            ui.label(egui::RichText::new(text).small().color(t.ink_dim))
                .on_hover_text(tr(
                    "Every Protobench project is open: anyone can use, study, change and share it.",
                    "Todo projeto do Protobench é aberto: qualquer um pode usar, estudar, mudar e compartilhar.",
                ));
        });
    }

    fn trouble(&self, ui: &mut Ui) {
        let t = theme::of(ui);
        if let Some(error) = &self.sim.error {
            ui.label(
                egui::RichText::new(tr("It stopped", "Parou"))
                    .strong()
                    .color(t.danger),
            );
            ui.label(egui::RichText::new(error).color(t.ink_dim));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if ui.input(|i| i.key_pressed(egui::Key::Space)) {
            self.sim.running = !self.sim.running;
        }
        let seconds = ui.input(|i| i.stable_dt);
        self.sim.hold(self.held);
        self.sim.frame(f64::from(seconds));

        let whole = ui.max_rect();
        self.bench(ui);
        let t = theme::of(ui);
        let ctx = ui.ctx().clone();
        let card = |name: &str, corner: Align2, offset: Vec2| {
            egui::Area::new(Id::unique(name))
                .anchor(corner, offset)
                .constrain(true)
        };
        let narrow = whole.width() < NARROW;

        card("title", Align2::LEFT_TOP, vec2(EDGE, EDGE)).show(&ctx, |ui| {
            theme::card(t).show(ui, |ui| self.title(ui));
        });
        let place = if narrow {
            (Align2::CENTER_BOTTOM, vec2(0.0, -EDGE))
        } else {
            (Align2::CENTER_TOP, vec2(0.0, EDGE))
        };
        card("transport", place.0, place.1).show(&ctx, |ui| {
            theme::card(t)
                .inner_margin(8)
                .show(ui, |ui| self.transport(ui));
        });
        if !narrow {
            card("measurements", Align2::RIGHT_TOP, vec2(-EDGE, EDGE)).show(&ctx, |ui| {
                theme::card(t).show(ui, |ui| {
                    ui.set_width(268.0);
                    self.measurements(ui);
                    ui.add_space(10.0);
                    self.scope(ui, 96.0);
                });
            });
        }
        if self.sim.error.is_some() {
            card("trouble", Align2::CENTER_CENTER, Vec2::ZERO).show(&ctx, |ui| {
                theme::card(t).show(ui, |ui| {
                    ui.set_max_width(420.0);
                    self.trouble(ui);
                });
            });
        }
        if let Some(reached) = self.sim.reached.filter(|_| !narrow) {
            card("slow", Align2::CENTER_TOP, vec2(0.0, EDGE + 62.0)).show(&ctx, |ui| {
                let text = tr("This computer reaches", "Este computador alcança");
                let text = format!("{text} {reached:.2}×");
                ui.label(egui::RichText::new(text).small().color(t.ink_dim));
            });
        }
        if let Some(thing) = self.asked {
            let (corner, offset, width) = if narrow {
                let width = (whole.width() - 2.0 * EDGE - 30.0).max(200.0);
                (Align2::CENTER_BOTTOM, vec2(0.0, -EDGE - 62.0), width)
            } else {
                (Align2::LEFT_TOP, vec2(EDGE, EDGE + 88.0), 288.0)
            };
            card("explanation", corner, offset).show(&ctx, |ui| {
                theme::card(t).show(ui, |ui| {
                    ui.set_width(width);
                    self.explanation(ui, thing);
                });
            });
        } else if narrow {
            card("chosen", Align2::CENTER_BOTTOM, vec2(0.0, -EDGE - 62.0)).show(&ctx, |ui| {
                theme::card(t)
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .show(ui, |ui| self.reading(ui));
            });
        }
        if !narrow {
            card("hint", Align2::LEFT_BOTTOM, vec2(EDGE + 2.0, -EDGE)).show(&ctx, |ui| {
                let text = tr(
                    "Click anything to learn what it is. Hold the push button to press it. Drag to turn, scroll to come closer.",
                    "Clique em qualquer coisa pra saber o que é. Segure o botão pra apertar. Arraste pra girar, role pra chegar perto.",
                );
                ui.label(egui::RichText::new(text).small().color(t.ink_faint));
            });
        }
        if self.sim.running || self.held.is_some() {
            ctx.request_repaint();
        }
    }
}

fn swatch(kind: Kind, t: Tokens) -> Color32 {
    match kind {
        Kind::Resistor { .. } => Color32::from_rgb(217, 195, 154),
        Kind::Led { color } => match color {
            LedColor::Red => Color32::from_rgb(230, 72, 62),
            LedColor::Yellow => Color32::from_rgb(232, 184, 52),
            LedColor::Green => Color32::from_rgb(76, 190, 102),
            LedColor::Blue => Color32::from_rgb(84, 128, 240),
        },
        Kind::Button => t.ink_faint,
    }
}

/// A round button with a drawn icon, filled when it is the main one.
fn round_button(
    ui: &mut Ui,
    name: &str,
    main: bool,
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> Response {
    let t = theme::of(ui);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
    let fill = match (main, response.hovered()) {
        (true, false) => t.accent,
        (true, true) => t.accent.gamma_multiply(0.88),
        (false, true) => t.raised,
        (false, false) => Color32::TRANSPARENT,
    };
    ui.painter().circle_filled(rect.center(), 18.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(1.5, t.ink);
        ui.painter().circle_stroke(rect.center(), 18.0, ring);
    }
    let ink = if main { t.surface } else { t.ink_dim };
    icon(ui.painter(), rect, ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response.on_hover_text(name)
}

/// One of a few choices side by side.
fn choice(ui: &mut Ui, name: &str, on: bool) -> Response {
    let t = theme::of(ui);
    let ink = if on { t.ink } else { t.ink_dim };
    let fill = if on { t.raised } else { Color32::TRANSPARENT };
    let text = theme::figure(name, 12.5, ink);
    ui.add(
        egui::Button::new(text)
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(18))
            .min_size(vec2(40.0, 36.0)),
    )
}

#[cfg(test)]
mod tests {
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;

    fn window(size: Vec2, theme: egui::Theme) -> Harness<'static, App> {
        Harness::builder()
            .with_size(size)
            .with_theme(theme)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(|cc| App::new(cc, Opened::example().unwrap()).unwrap())
    }

    /// Writes what the window looks like to `$PROTOBENCH_PICTURES`, if set.
    fn picture(harness: &mut Harness<'static, App>, name: &str) {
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
    fn place(harness: &Harness<'static, App>, thing: Thing, size: Vec2) -> Pos2 {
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
        }
        harness.get_by_label(tr("Close", "Fechar")).click();
        harness.run_steps(2);
        assert_eq!(harness.state().asked, None);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn it_fits_a_phone() {
        let mut harness = window(vec2(390.0, 760.0), egui::Theme::Dark);
        harness.run_steps(6);
        picture(&mut harness, "phone.png");
        let at = place(&harness, Thing::Chip, vec2(390.0, 760.0));
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(1);
        harness.drop_at(at);
        harness.run_steps(2);
        assert_eq!(harness.state().asked, Some(Thing::Chip));
        picture(&mut harness, "phone-chip.png");
    }
}
