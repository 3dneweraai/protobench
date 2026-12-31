//! What is drawn over the bench for a person to follow: current, names, and
//! what is pointed at.

use eframe::egui::{
    Color32, Key, Modifiers, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo,
    epaint::TextShape, pos2, vec2,
};
use protobench_project::{Along, Link, Part, Shows, Terminal};
use protobench_view::{Camera, Thing};

use crate::{
    app::{App, Carry, NARROW},
    bars::{Bar, OnBar},
    explain,
    feature::{Action, Feature, Section, Sign},
    files::one_line,
    select::locked_word,
    sim::{GAP, STILL},
    theme::{self, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("overlay")
    .actions(ACTIONS)
    .shows(&[
        ("the labels", |app| app.shown.labels),
        ("the current", |app| app.shown.current),
    ])
    .bar(&[
        OnBar::new("labels", Bar::Views, 30)
            .after_a_line()
            .leaves(20),
        OnBar::new("current", Bar::Views, 31).leaves(20),
    ]);

const ACTIONS: &[Action] = &[
    Action::new(
        "labels",
        Section::Bench,
        ["Labels", "Legendas"],
        "names tags pins nomes etiquetas rotulos pinos show hide mostrar esconder",
        Sign::Icon(icon::LABELS),
        |app, _| app.show(|shown| shown.labels ^= true),
    )
    .key(Modifiers::NONE, Key::L)
    .on(|app| app.shown.labels)
    .at(30),
    Action::new(
        "current",
        Section::Bench,
        ["Current moving", "Energia passando"],
        "electricity flow corrente eletricidade fluxo show hide mostrar esconder",
        Sign::Icon(icon::CURRENT),
        |app, _| app.show(|shown| shown.current ^= true),
    )
    .key(Modifiers::NONE, Key::E)
    .on(|app| app.shown.current)
    .at(40),
];

/// What a stretch goes along, when it is something of the bench.
fn carrier(link: &Link) -> Option<Thing> {
    match link.along {
        Along::Wire(n) => Some(Thing::Wire(n)),
        Along::Part(n) => Some(Thing::Part(n)),
        Along::Strip => None,
    }
}

impl App {
    /// The way along a stretch, over the desk.
    fn stretch(&self, link: &Link) -> Vec<glam::Vec3> {
        let scene = &self.sim.scene;
        let path = match link.along {
            Along::Wire(n) => scene.wire_path(n).unwrap_or_default().to_vec(),
            Along::Part(n) => scene.part_path(n, link.branch).unwrap_or_default().to_vec(),
            Along::Strip => Vec::new(),
        };
        let lift = glam::Vec3::Y * 0.2;
        let mut whole = vec![scene.place(link.from) + lift];
        whole.extend(path);
        whole.push(scene.place(link.to) + lift);
        whole
    }

    /// Where a point of the desk is in the window, and how many points a
    /// millimeter is there.
    pub(crate) fn projection(
        &self,
        rect: Rect,
    ) -> impl Fn(glam::Vec3) -> Option<(Pos2, f32)> + use<> {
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
    pub(crate) fn current(&self, ui: &Ui, circuit: Option<&[bool]>) {
        let t = theme::of(ui);
        let painter = ui.painter();
        let project = self.projection(ui.max_rect());
        let away = self.away();
        for (n, link) in self.sim.paths.links().iter().enumerate() {
            if link.is_inside_board() || carrier(link).is_some_and(|thing| away.contains(&thing)) {
                continue;
            }
            let on = circuit.map(|c| c[n]);
            if on == Some(false) {
                continue;
            }
            let path = self.stretch(link);
            if link.along == Along::Strip && (self.shown.current || on.is_some()) {
                // The joint under the plastic, always there to be seen.
                let ends: Vec<_> = path.iter().filter_map(|p| project(*p)).collect();
                if let [first, .., last] = ends[..] {
                    let strength = if on.is_some() { 0.75 } else { 0.4 };
                    let wide = first.1 * 1.1;
                    let stroke = Stroke::new(wide, t.accent.gamma_multiply(strength));
                    painter.line_segment([first.0, last.0], stroke);
                }
            }
            if !self.shown.current || self.sim.flow[n].abs() < STILL {
                continue;
            }
            let (size, light) = strength(self.sim.flow[n]);
            // The first dot is as far in as the current has moved.
            let mut next = self.sim.moved[n];
            for pair in path.windows(2) {
                let length = pair[0].distance(pair[1]);
                while next < length {
                    let at = pair[0].lerp(pair[1], next / length);
                    if let Some((at, scale)) = project(at) {
                        // Less current is smaller and fainter, too.
                        let radius = (scale * 0.55 * size).clamp(1.2, 9.0);
                        let rim = Color32::from_black_alpha(150).gamma_multiply(light);
                        painter.circle_filled(at, radius * 1.35, rim);
                        let spark = Color32::from_rgb(255, 238, 150).gamma_multiply(light);
                        painter.circle_filled(at, radius, spark);
                    }
                    next += GAP;
                }
                next -= length;
            }
        }
    }

    /// How full each capacitor is: a gauge beside it, and an arrow for what it is
    /// doing.
    pub(crate) fn stores(&self, ui: &Ui, circuit: Option<&[bool]>) {
        if !self.shown.current {
            return;
        }
        let t = theme::of(ui);
        let away = self.away();
        let project = self.projection(ui.max_rect());
        for (n, link) in self.sim.paths.links().iter().enumerate() {
            let Along::Part(part) = link.along else {
                continue;
            };
            let kind = self.sim.opened.project.parts[part].kind;
            let stores = kind.package().is_store();
            let is_away = away.contains(&Thing::Part(part));
            if !stores || is_away || circuit.is_some_and(|c| !c[n]) {
                continue;
            }
            let Some(body) = self.sim.scene.body(Thing::Part(part)) else {
                continue;
            };
            let middle = (body.min + body.max) / 2.0;
            let ends = [middle.with_y(body.min.y + 1.0), middle.with_y(body.max.y)];
            let [Some((low, scale)), Some((high, _))] = ends.map(&project) else {
                continue;
            };
            let aside = vec2((body.max.x - body.min.x) * scale * 0.5 + 6.0, 0.0);
            let tall = (low.y - high.y).max(26.0);
            let wide = (scale * 1.5).clamp(5.0, 11.0);
            let tube = Rect::from_min_max(
                pos2(high.x + aside.x, low.y - tall),
                pos2(high.x + aside.x + wide, low.y),
            );
            let volts = self.sim.built.voltage(part);
            #[allow(clippy::cast_possible_truncation)]
            let full = (volts.abs() / 5.0).clamp(0.0, 1.0) as f32;
            let round = wide / 2.0;
            let painter = ui.painter();
            painter.rect_filled(tube.expand(1.5), round + 1.5, t.surface);
            painter.rect_filled(tube, round, t.inset);
            let mut level = tube;
            level.min.y = tube.max.y - tall * full;
            // From empty to full, from blue to the color of what moves.
            let ink = t
                .accent
                .lerp_to_gamma(Color32::from_rgb(255, 214, 80), full);
            painter.rect_filled(level, round.min(level.height() / 2.0), ink);
            let edge = Stroke::new(1.0, t.rule_strong);
            painter.rect_stroke(tube, round, edge, StrokeKind::Outside);

            // Up while it takes, down while it gives, for the size of the current.
            let taken = self.sim.flow[n] * volts.signum();
            if taken.abs() < STILL {
                continue;
            }
            let (size, light) = strength(taken);
            let way = if taken > 0.0 { -1.0 } else { 1.0 };
            let at = pos2(tube.center().x, tube.top() - 9.0);
            let half = 5.0 * size;
            let points = vec![
                at + vec2(0.0, half * way),
                at + vec2(-half * 0.8, -half * 0.6 * way),
                at + vec2(half * 0.8, -half * 0.6 * way),
            ];
            let ink = if taken > 0.0 { t.ok } else { t.warn };
            let ink = ink.gamma_multiply(light);
            painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
        }
    }

    /// Sound leaving the buzzers that have power.
    pub(crate) fn sound(&self, ui: &Ui) {
        if !self.shown.current {
            return;
        }
        let t = theme::of(ui);
        let away = self.away();
        let project = self.projection(ui.max_rect());
        for (n, link) in self.sim.paths.links().iter().enumerate() {
            let Along::Part(part) = link.along else {
                continue;
            };
            // One that beeps by itself sounds while enough goes through it;
            // a passive one, while it is given a note.
            let package = self.sim.opened.project.parts[part].kind.package();
            let sounds = if package.shows.contains(&Shows::Note) {
                self.sim.voice(part).is_some()
            } else {
                let least = package.sounds_from();
                least.is_some_and(|least| self.sim.flow[n].abs() >= least)
            };
            if !sounds || away.contains(&Thing::Part(part)) {
                continue;
            }
            let Some((at, scale)) = self.sim.scene.top(Thing::Part(part)).and_then(&project) else {
                continue;
            };
            let time = ui.input(|i| i.time);
            for ring in 0..3_u8 {
                #[allow(clippy::cast_possible_truncation)]
                let age = (time * 1.4 + f64::from(ring) / 3.0).fract() as f32;
                let ink = t.accent.gamma_multiply((1.0 - age) * 0.8);
                let stroke = Stroke::new(2.0, ink);
                ui.painter()
                    .circle_stroke(at, scale * (2.0 + age * 14.0), stroke);
            }
        }
    }

    /// The name of each pin, turned to whoever looks, when there is room to read
    /// it: from close, or while a wire looks for one.
    pub(crate) fn pin_names(&self, ui: &Ui) {
        let t = theme::of(ui);
        let project = self.projection(ui.max_rect());
        let wiring = matches!(self.carry, Some(Carry::Wire { .. }));
        // A wire in hand needs to know where it goes, labels or not.
        if !self.shown.labels && !wiring {
            return;
        }
        // What has them all around it does not have them twice.
        let named = self.named_around();
        let used: Vec<Terminal> = self.sim.paths.links().iter().map(|l| l.from).collect();
        let scene = &self.sim.scene;
        let away = self.away();
        for (thing, top) in scene.board_pins().chain(scene.loose_legs()) {
            let Some((at, scale)) = project(top + glam::Vec3::Y * 0.6) else {
                continue;
            };
            // Loose legs have more room between them.
            let is_leg = matches!(thing, Thing::Leg { .. });
            let apart = scale * if is_leg { 4.0 } else { 2.54 };
            if apart < if wiring { 8.0 } else { 15.0 } {
                continue;
            }
            let (name, taken) = match thing {
                Thing::Pin(_) | Thing::OtherPin(_) if named == Some(Thing::Board) => continue,
                Thing::Pin(pin) => (explain::pin_name(pin), used.contains(&pin)),
                Thing::OtherPin(name) => {
                    let name = name.split(' ').next().unwrap_or(name);
                    (name.to_owned(), true)
                }
                Thing::Leg { part, .. } if away.contains(&Thing::Part(part)) => continue,
                Thing::Leg { part, .. } if named == Some(Thing::Part(part)) => continue,
                Thing::Leg { part, leg } => {
                    let kind = self.sim.opened.project.parts[part].kind;
                    let name = kind.legs()[leg];
                    let name = if name == "-" { "−" } else { name };
                    if name.is_empty() {
                        continue;
                    }
                    (name.to_owned(), false)
                }
                _ => continue,
            };
            let ink = match (wiring, taken) {
                (true, false) => t.accent,
                (true, true) => t.ink_faint,
                (false, _) => t.ink,
            };
            let font = theme::bold((apart * 0.56).clamp(7.0, 12.5));
            let text = ui.painter().layout_no_wrap(name, font, ink);
            let (long, tall) = (text.size().x, text.size().y);
            // Standing up, over its hole: a row of them fits side by side.
            let gap = scale * 1.4 + 3.0;
            let back = Rect::from_min_max(
                pos2(at.x - tall / 2.0, at.y - gap - long - 4.0),
                pos2(at.x + tall / 2.0, at.y - gap + 4.0),
            );
            ui.painter()
                .rect_filled(back, 3.0, t.surface.gamma_multiply(0.86));
            let corner = pos2(at.x - tall / 2.0, at.y - gap);
            let quarter = -std::f32::consts::FRAC_PI_2;
            let text = TextShape::new(corner, text, ink).with_angle(quarter);
            ui.painter().add(text);
        }
    }

    /// What each long wire is for, written on it; and over the parts, what
    /// they are called and what they feel. Answers the room all that takes,
    /// with what was `taken` before.
    pub(crate) fn tags(
        &self,
        ui: &Ui,
        circuit: Option<&[bool]>,
        mut taken: Vec<Rect>,
    ) -> Vec<Rect> {
        if !self.shown.labels {
            return taken;
        }
        let t = theme::of(ui);
        let rect = ui.max_rect();
        let project = self.projection(rect);
        let away = self.away();
        // What each sensor feels, over it; and over that, clear of it, the
        // names people gave and what is locked.
        for with_name in [false, true] {
            for (n, part) in self.sim.opened.project.parts.iter().enumerate() {
                let is_away = away.contains(&Thing::Part(n));
                if is_away || (part.name.is_some() || part.locked) != with_name {
                    continue;
                }
                let links = self.sim.paths.links().iter();
                let mut on = links.zip(circuit.unwrap_or_default());
                let is_on = on.any(|(link, on)| *on && link.along == Along::Part(n));
                if circuit.is_some() && !is_on && self.asked != Some(Thing::Part(n)) {
                    continue;
                }
                let above = |at: glam::Vec3| project(at + glam::Vec3::Y * 2.0);
                let top = self.sim.scene.top(Thing::Part(n)).and_then(above);
                let Some((at, _)) = top else {
                    continue;
                };
                if with_name {
                    Self::name_tag(ui, n, part, at, &mut taken);
                } else if let Some(text) = explain::reading(part.kind) {
                    let font = theme::bold(if rect.width() < NARROW { 9.5 } else { 11.0 });
                    let text = ui.painter().layout_no_wrap(text, font, t.ink);
                    let size = text.size() + vec2(12.0, 6.0);
                    let label = Rect::from_center_size(at - vec2(0.0, size.y / 2.0 + 2.0), size);
                    taken.push(label);
                    let fill = t.surface.gamma_multiply(0.92);
                    ui.painter().rect_filled(label, 6.0, fill);
                    ui.painter().galley(label.min + vec2(6.0, 3.0), text, t.ink);
                }
            }
        }
        for (n, link) in self.sim.paths.links().iter().enumerate() {
            let Along::Wire(wire) = link.along else {
                continue;
            };
            if away.contains(&Thing::Wire(wire)) || circuit.is_some_and(|c| !c[n]) {
                continue;
            }
            let path = self.sim.scene.wire_path(wire).unwrap_or_default();
            let length: f32 = path.windows(2).map(|p| p[0].distance(p[1])).sum();
            // On a short one the text would hide what it is about.
            let Some(text) = explain::tag(wire, &self.sim).filter(|_| length > 30.0) else {
                continue;
            };
            let font = theme::medium(if rect.width() < NARROW { 10.0 } else { 11.5 });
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
        taken
    }

    /// The tag of a part that has a name of its own or is locked, over the
    /// point `at`: the padlock, the name, what it is known by, and what it
    /// feels.
    fn name_tag(ui: &Ui, n: usize, part: &Part, at: Pos2, taken: &mut Vec<Rect>) {
        let t = theme::of(ui);
        let whole = ui.max_rect();
        let narrow = whole.width() < NARROW;
        let (large, widest) = if narrow { (9.5, 110.0) } else { (11.0, 160.0) };
        let mut texts = Vec::new();
        if let Some(name) = &part.name {
            let name = one_line(ui, name, theme::bold(large), t.ink, widest);
            texts.push((name, t.ink));
        }
        let line = |text: &str, font, ink| ui.painter().layout_no_wrap(text.to_owned(), font, ink);
        texts.push((
            line(&part.id, theme::medium(large - 1.0), t.ink_dim),
            t.ink_dim,
        ));
        if let Some(text) = explain::reading(part.kind) {
            texts.push((line(&text, theme::bold(large), t.ink), t.ink));
        }
        let lock = if part.locked { 13.0 } else { 0.0 };
        let tall = texts.iter().map(|(text, _)| text.size().y);
        let tall = tall.fold(0.0, f32::max) + 6.0;
        let between = 6.0;
        let long: f32 = texts.iter().map(|(text, _)| text.size().x + between).sum();
        let size = vec2(long - between + lock + 12.0, tall);
        let mut label = Rect::from_center_size(at - vec2(0.0, tall / 2.0 + 2.0), size);
        // All of it in the window, and up until it covers no other one.
        let room = whole.shrink(4.0);
        let aside = (room.left() - label.left()).max(0.0) + (room.right() - label.right()).min(0.0);
        label = label.translate(vec2(aside, 0.0));
        for _ in 0..4 {
            let covers = taken
                .iter()
                .find(|other| other.expand(1.0).intersects(label));
            let Some(other) = covers else { break };
            label = label.translate(vec2(0.0, other.top() - 2.0 - label.bottom()));
        }
        taken.push(label);
        let painter = ui.painter();
        painter.rect_filled(label, 6.0, t.surface.gamma_multiply(0.92));
        let mut left = label.left() + 6.0;
        if part.locked {
            let middle = pos2(left + 4.0, label.center().y);
            theme::padlock(painter, middle, t.accent, 10.5, true);
            left += lock;
        }
        let is_cut = part.name.is_some() && texts[0].0.elided;
        for (text, ink) in texts {
            let wide = text.size().x;
            let corner = pos2(left, label.center().y - text.size().y / 2.0);
            painter.galley(corner, text, ink);
            left += wide + between;
        }
        let said = if part.locked {
            format!("{} · {}", part.called(), locked_word())
        } else {
            part.called().to_owned()
        };
        let id = ui.scope_id().with(("the tag of a part", n));
        let tag = ui.interact(label, id, Sense::hover());
        tag.widget_info(|| WidgetInfo::labeled(Role::Label, true, &said));
        if is_cut {
            tag.on_hover_text(part.called());
        }
    }

    /// Draws around something on the bench.
    pub(crate) fn outline(&self, ui: &Ui, thing: Thing, stroke: Stroke) {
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
}

/// How large and how bright a current is drawn: 1 at 10 mA.
fn strength(current: f64) -> (f32, f32) {
    #[allow(clippy::cast_possible_truncation)]
    let share = (current.abs() / 0.01).sqrt() as f32;
    (share.powf(0.35).clamp(0.6, 1.5), share.clamp(0.35, 1.0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_shows_over_the_bench_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[("legendas", "labels"), ("labels", "labels")]);
    }
}
