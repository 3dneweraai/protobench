//! How the window looks: panels of frosted glass over the bench, Inter for
//! words, thin line icons, and one blue to point with.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, TextureId, Ui,
    Vec2, Visuals,
    epaint::{RectShape, Shadow},
    pos2, vec2,
};
use protobench_project::Paper;

/// The colors of a theme, named by the job they do.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tokens {
    pub(crate) dark: bool,
    /// Behind everything.
    pub(crate) deep: Color32,
    /// Over the glass, for it to be read on.
    tint: Color32,
    /// Small things over the bench, with no glass.
    pub(crate) surface: Color32,
    /// What lifts off a panel: a row under the pointer, a button.
    pub(crate) raised: Color32,
    /// What is carved into it: fields, tracks.
    pub(crate) inset: Color32,
    /// The chosen one of a few.
    knob: Color32,
    pub(crate) rule: Color32,
    pub(crate) rule_strong: Color32,
    /// Light caught by the edge of the glass.
    edge: Color32,
    pub(crate) ink: Color32,
    pub(crate) ink_dim: Color32,
    pub(crate) ink_faint: Color32,
    pub(crate) accent: Color32,
    pub(crate) accent_soft: Color32,
    pub(crate) ok: Color32,
    pub(crate) warn: Color32,
    pub(crate) danger: Color32,
}

fn veil(shade: u8, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(shade, shade, shade, alpha)
}

fn night() -> Tokens {
    Tokens {
        dark: true,
        deep: Color32::from_rgb(14, 13, 11),
        tint: Color32::from_rgba_unmultiplied(32, 32, 36, 160),
        surface: Color32::from_rgb(38, 38, 41),
        raised: veil(255, 20),
        inset: Color32::from_black_alpha(70),
        knob: Color32::from_rgb(99, 99, 104),
        rule: veil(255, 22),
        rule_strong: veil(255, 44),
        edge: veil(255, 40),
        ink: Color32::from_rgb(245, 245, 247),
        ink_dim: Color32::from_rgb(174, 174, 180),
        ink_faint: Color32::from_rgb(134, 134, 141),
        accent: Color32::from_rgb(64, 156, 255),
        accent_soft: Color32::from_rgba_unmultiplied(64, 156, 255, 56),
        ok: Color32::from_rgb(50, 215, 75),
        warn: Color32::from_rgb(255, 179, 64),
        danger: Color32::from_rgb(255, 105, 97),
    }
}

fn day() -> Tokens {
    Tokens {
        dark: false,
        deep: Color32::from_rgb(228, 223, 212),
        tint: Color32::from_rgba_unmultiplied(250, 250, 252, 176),
        surface: Color32::from_rgb(252, 252, 253),
        raised: veil(0, 14),
        inset: veil(0, 16),
        knob: Color32::WHITE,
        rule: veil(0, 24),
        rule_strong: veil(0, 48),
        edge: veil(255, 210),
        ink: Color32::from_rgb(29, 29, 31),
        ink_dim: Color32::from_rgb(84, 84, 90),
        ink_faint: Color32::from_rgb(108, 108, 114),
        accent: Color32::from_rgb(0, 100, 224),
        accent_soft: Color32::from_rgba_unmultiplied(0, 100, 224, 36),
        ok: Color32::from_rgb(28, 138, 52),
        warn: Color32::from_rgb(178, 96, 0),
        danger: Color32::from_rgb(200, 40, 34),
    }
}

/// The paper of a note, and what is written on it.
pub(crate) fn paper(dark: bool, paper: Paper) -> (Color32, Color32) {
    let rgb = Color32::from_rgb;
    match (dark, paper) {
        (false, Paper::Yellow) => (rgb(255, 236, 153), rgb(66, 50, 0)),
        (false, Paper::Blue) => (rgb(190, 222, 255), rgb(0, 44, 92)),
        (false, Paper::Green) => (rgb(196, 238, 190), rgb(8, 58, 20)),
        (false, Paper::Pink) => (rgb(255, 205, 220), rgb(92, 10, 42)),
        // Dimmer at night, not to shine in the eyes.
        (true, Paper::Yellow) => (rgb(214, 186, 92), rgb(38, 28, 0)),
        (true, Paper::Blue) => (rgb(128, 172, 216), rgb(0, 24, 54)),
        (true, Paper::Green) => (rgb(134, 188, 130), rgb(2, 36, 12)),
        (true, Paper::Pink) => (rgb(216, 142, 166), rgb(56, 2, 24)),
    }
}

/// The colors of whatever theme is on screen.
pub(crate) fn of(ui: &Ui) -> Tokens {
    tokens(ui.visuals().dark_mode)
}

/// The same, for whoever has no panel yet.
pub(crate) fn tokens(dark: bool) -> Tokens {
    if dark { night() } else { day() }
}

/// The icons, by what they do. Phosphor, drawn as a font.
pub(crate) mod icon {
    pub(crate) const SIDEBAR: char = '\u{EC24}';
    pub(crate) const INSPECTOR: char = '\u{E434}';
    pub(crate) const PLAY: char = '\u{E3D0}';
    pub(crate) const PAUSE: char = '\u{E39E}';
    pub(crate) const RESTART: char = '\u{E038}';
    pub(crate) const UNDO: char = '\u{E08A}';
    pub(crate) const REDO: char = '\u{E08C}';
    pub(crate) const SEARCH: char = '\u{E30C}';
    pub(crate) const TRASH: char = '\u{E4A6}';
    pub(crate) const TURN: char = '\u{E036}';
    pub(crate) const CLOSE: char = '\u{E4F6}';
    pub(crate) const PLUS: char = '\u{E3D4}';
    pub(crate) const NEW: char = '\u{E236}';
    pub(crate) const EXAMPLE: char = '\u{E2DC}';
    pub(crate) const WIRE: char = '\u{E39C}';
    pub(crate) const WARNING: char = '\u{E4E0}';
    pub(crate) const INFO: char = '\u{E2CE}';
    pub(crate) const LABELS: char = '\u{E478}';
    pub(crate) const CURRENT: char = '\u{E2DE}';
    pub(crate) const NEXT: char = '\u{E13A}';
    pub(crate) const SERIAL: char = '\u{EA9E}';
    pub(crate) const SHARE: char = '\u{EAF0}';
}

fn family(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}

pub(crate) fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub(crate) fn medium(size: f32) -> FontId {
    FontId::new(size, family("medium"))
}

pub(crate) fn bold(size: f32) -> FontId {
    FontId::new(size, family("semibold"))
}

pub(crate) fn icons(size: f32) -> FontId {
    FontId::new(size, family("icons"))
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, data) in [
        ("inter", &include_bytes!("../assets/Inter-Regular.ttf")[..]),
        ("inter-medium", include_bytes!("../assets/Inter-Medium.ttf")),
        (
            "inter-semibold",
            include_bytes!("../assets/Inter-SemiBold.ttf"),
        ),
        (
            "jetbrains",
            include_bytes!("../assets/JetBrainsMono-Regular.ttf"),
        ),
        ("phosphor", include_bytes!("../assets/Phosphor.ttf")),
    ] {
        let data = Arc::new(FontData::from_static(data));
        fonts.font_data.insert(name.to_owned(), data);
    }
    // What came with egui stays behind ours, for what ours has not.
    let rest = fonts.families[&FontFamily::Proportional].clone();
    let with = |first: &str| {
        let mut all = vec![first.to_owned()];
        all.extend(rest.iter().cloned());
        all
    };
    let families = [
        (FontFamily::Proportional, with("inter")),
        (family("medium"), with("inter-medium")),
        (family("semibold"), with("inter-semibold")),
        (family("icons"), vec!["phosphor".to_owned()]),
    ];
    fonts.families.extend(families);
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.insert(0, "jetbrains".to_owned());
    }
    fonts
}

pub(crate) fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_visuals_of(egui::Theme::Dark, visuals(night()));
    ctx.set_visuals_of(egui::Theme::Light, visuals(day()));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, bold(15.0)),
            (TextStyle::Body, regular(13.0)),
            (TextStyle::Button, medium(12.5)),
            (TextStyle::Small, regular(11.5)),
            (
                TextStyle::Monospace,
                FontId::new(12.0, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.interaction.selectable_labels = false;
    });
}

fn visuals(t: Tokens) -> Visuals {
    let mut visuals = if t.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.panel_fill = t.deep;
    visuals.window_fill = t.surface;
    visuals.window_stroke = Stroke::new(1.0, t.rule);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.override_text_color = Some(t.ink);
    visuals.hyperlink_color = t.accent;
    visuals.extreme_bg_color = t.inset;
    visuals.selection.bg_fill = t.accent.gamma_multiply(0.45);
    visuals.selection.stroke = Stroke::new(1.5, t.accent);
    visuals.slider_trailing_fill = true;
    for state in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
    ] {
        state.corner_radius = CornerRadius::same(7);
        state.bg_stroke = Stroke::NONE;
        state.bg_fill = t.raised;
        state.weak_bg_fill = t.raised;
        state.expansion = 0.0;
    }
    visuals
}

/// The bench behind the panels, softened, and the window it fills.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Glass {
    pub(crate) picture: TextureId,
    pub(crate) whole: Rect,
}

impl Glass {
    /// The shapes of a pane.
    fn pane(self, t: Tokens, rect: Rect, radius: u8) -> Shape {
        let round = CornerRadius::same(radius);
        let shadow = Shadow {
            offset: [0, 10],
            blur: 34,
            spread: 0,
            color: Color32::from_black_alpha(if t.dark { 105 } else { 38 }),
        };
        let part = |at: egui::Pos2| {
            let at = (at - self.whole.min) / self.whole.size();
            pos2(at.x, at.y)
        };
        let behind = Rect::from_min_max(part(rect.min), part(rect.max));
        let outside = Color32::from_black_alpha(if t.dark { 120 } else { 26 });
        Shape::Vec(vec![
            shadow.as_shape(rect, round).into(),
            RectShape::filled(rect, round, Color32::WHITE)
                .with_texture(self.picture, behind)
                .into(),
            RectShape::filled(rect, round, t.tint).into(),
            RectShape::stroke(rect, round, Stroke::new(1.0, t.edge), StrokeKind::Inside).into(),
            RectShape::stroke(rect, round, Stroke::new(0.5, outside), StrokeKind::Outside).into(),
        ])
    }

    /// A stretch of the pane over what is on it, `from` this much at its top
    /// `to` this much at its bottom: what scrolls under it fades into the
    /// glass.
    pub(crate) fn fade(self, ui: &Ui, rect: Rect, from: f32, to: f32) {
        let t = of(ui);
        let part = |at: egui::Pos2| {
            let at = (at - self.whole.min) / self.whole.size();
            pos2(at.x, at.y)
        };
        let glass = (self.picture, Color32::WHITE);
        for (texture, color) in [glass, (TextureId::default(), t.tint)] {
            let mut mesh = egui::Mesh::with_texture(texture);
            for (at, much) in [
                (rect.left_top(), from),
                (rect.right_top(), from),
                (rect.left_bottom(), to),
                (rect.right_bottom(), to),
            ] {
                let uv = if texture == self.picture {
                    part(at)
                } else {
                    egui::epaint::WHITE_UV
                };
                let color = color.gamma_multiply(much);
                mesh.vertices
                    .push(egui::epaint::Vertex { pos: at, uv, color });
            }
            mesh.indices = vec![0, 1, 2, 2, 1, 3];
            ui.painter().add(Shape::mesh(mesh));
        }
    }

    /// What a list has above and below what of it shows fades at its edges,
    /// for it to be seen that the list goes on.
    pub(crate) fn fade_ends<R>(self, ui: &Ui, list: &egui::scroll_area::ScrollAreaOutput<R>) {
        let view = list.inner_rect;
        let above = list.state.clamped_offset().y;
        let below = list.content_size.y - view.height() - above;
        let much = |hidden: f32| (hidden / 12.0).clamp(0.0, 1.0);
        let edge = vec2(view.width(), 20.0_f32.min(view.height() / 2.0));
        if much(above) > 0.0 {
            let top = Rect::from_min_size(view.min, edge);
            self.fade(ui, top, much(above), 0.0);
        }
        if much(below) > 0.0 {
            let foot = Rect::from_min_size(view.max - edge, edge);
            self.fade(ui, foot, 0.0, much(below));
        }
    }

    /// What may be taller than there is room for: past `tall` it scrolls, and
    /// what an edge cuts fades into the glass there, for it to be seen that
    /// there is more. The bar is beside what scrolls, over the margin of the
    /// pane.
    pub(crate) fn scroll<R>(
        self,
        ui: &mut Ui,
        name: &str,
        tall: f32,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        /// How much of the margin the bar has.
        const BESIDE: f32 = 5.0;
        /// Where it stops is rounded to a pixel: less than one is no more.
        const HAIR: f32 = 1.0;
        let mut room = ui.available_rect_before_wrap();
        let wide = room.width();
        room.max.x += BESIDE;
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(room));
        // The edges fade into the glass, and not into a color.
        inner.spacing_mut().scroll.fade.strength = 0.0;
        let area = egui::ScrollArea::vertical()
            .id_salt(name)
            .max_height(tall)
            .auto_shrink([false, true]);
        let shown = area.show(&mut inner, |ui| {
            ui.set_max_width(wide);
            // It clips only the way it scrolls.
            let view = ui.clip_rect();
            let view = Rect::from_x_y_ranges(ui.max_rect().x_range(), view.y_range());
            let start = ui.cursor().top();
            let added = add(ui);
            let end = ui.min_rect().bottom();
            let above = ((view.top() - start - HAIR) / 12.0).clamp(0.0, 1.0);
            let below = ((end - view.bottom() - HAIR) / 12.0).clamp(0.0, 1.0);
            let deep = vec2(view.width(), 26.0);
            if above > 0.0 {
                self.fade(ui, Rect::from_min_size(view.min, deep), above, 0.0);
            }
            if below > 0.0 {
                let edge = Rect::from_min_size(view.left_bottom() - vec2(0.0, deep.y), deep);
                self.fade(ui, edge, 0.0, below);
            }
            added
        });
        // As tall as what it shows, where that is less than there is room for.
        let mut taken = inner.min_rect();
        taken.max.x -= BESIDE;
        ui.advance_cursor_after_rect(taken);
        shown.inner
    }

    /// A sheet that covers most of the bench. There is a great deal to read
    /// on it, so little of what is behind shows through.
    pub(crate) fn sheet(self, ui: &Ui, rect: Rect, radius: u8) {
        let t = of(ui);
        let (red, green, blue, _) = t.surface.to_tuple();
        let veil = Color32::from_rgba_unmultiplied(red, green, blue, 214);
        ui.painter().add(self.pane(t, rect, radius));
        ui.painter().rect_filled(rect, radius, veil);
    }

    /// A panel of glass as large as what is in it.
    pub(crate) fn panel<R>(
        self,
        ui: &mut Ui,
        radius: u8,
        margin: impl Into<Margin>,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let t = of(ui);
        let place = ui.painter().add(Shape::Noop);
        let shown = Frame::new().inner_margin(margin).show(ui, add);
        let pane = self.pane(t, shown.response.rect, radius);
        ui.painter().set(place, pane);
        shown.inner
    }
}

/// The title of a section.
pub(crate) fn section(t: Tokens, text: &str) -> RichText {
    RichText::new(text).font(bold(11.0)).color(t.ink_faint)
}

/// A number being read.
pub(crate) fn figure(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Monospace))
        .color(color)
}

/// A line between two groups of buttons.
pub(crate) fn divider(ui: &mut Ui) {
    let t = of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 20.0), Sense::hover());
    let stroke = Stroke::new(1.0, t.rule_strong);
    ui.painter().vline(rect.center().x, rect.y_range(), stroke);
}

/// A line across a panel.
pub(crate) fn rule(ui: &mut Ui) {
    let t = of(ui);
    ui.add_space(5.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.rule));
    ui.add_space(5.0);
}

/// A button that is only an icon. `on` keeps it lit.
pub(crate) fn icon_button(ui: &mut Ui, icon: char, name: &str, on: bool) -> Response {
    drawn_button(ui, name, on, |painter, middle, ink| {
        painter.text(middle, egui::Align2::CENTER_CENTER, icon, icons(17.0), ink);
    })
}

/// A square button with a picture that `draw` paints around its middle, in
/// the ink it is given.
pub(crate) fn drawn_button(
    ui: &mut Ui,
    name: &str,
    on: bool,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> Response {
    drawn_button_of(ui, 30.0, name, on, draw)
}

/// The same, with sides of that length.
pub(crate) fn drawn_button_of(
    ui: &mut Ui,
    side: f32,
    name: &str,
    on: bool,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> Response {
    bar_button(ui, Vec2::splat(side), name, on, draw)
}

/// The same, in a place of that size: it is drawn as a square in the middle,
/// and all of the place is pressed.
pub(crate) fn bar_button(
    ui: &mut Ui,
    place: Vec2,
    name: &str,
    on: bool,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> Response {
    let t = of(ui);
    let (place, response) = ui.allocate_exact_size(place, Sense::click());
    let rect = Rect::from_center_size(place.center(), Vec2::splat(place.width()));
    let enabled = ui.is_enabled();
    let (fill, ink) = match (on, response.hovered() && enabled) {
        (true, _) => (t.accent_soft, t.accent),
        (false, true) => (t.raised, t.ink),
        (false, false) => (Color32::TRANSPARENT, t.ink_dim),
    };
    let ink = if enabled {
        ink
    } else {
        t.ink_faint.gamma_multiply(0.45)
    };
    let fill = if response.is_pointer_button_down_on() {
        t.rule_strong
    } else {
        fill
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(rect, 8.0, ring, StrokeKind::Inside);
    }
    draw(ui.painter(), rect.center(), ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    response.on_hover_text(name)
}

/// A button with words, and an icon before them.
pub(crate) fn button(ui: &mut Ui, icon: char, name: &str, ink: Color32) -> Response {
    button_with(ui, name, ink, |painter, middle, ink| {
        let center = egui::Align2::CENTER_CENTER;
        painter.text(middle, center, icon, icons(15.0), ink);
    })
}

/// A button with a word, and before it what `draw` puts around the point it is
/// given.
pub(crate) fn button_with(
    ui: &mut Ui,
    name: &str,
    ink: Color32,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> Response {
    button_as_tall(ui, 28.0, name, ink, draw)
}

/// How tall what is in a panel is where a finger may press it.
pub(crate) const FINGER: f32 = 34.0;

/// The same, that tall.
pub(crate) fn button_as_tall(
    ui: &mut Ui,
    tall: f32,
    name: &str,
    ink: Color32,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> Response {
    let t = of(ui);
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), medium(12.5), ink);
    let size = vec2(text.size().x + 40.0, tall);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() {
        t.rule_strong
    } else {
        t.raised
    };
    ui.painter().rect_filled(rect, 7.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(rect, 7.0, ring, StrokeKind::Inside);
    }
    draw(ui.painter(), rect.left_center() + vec2(18.0, 0.0), ink);
    let at = pos2(rect.left() + 30.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, ink);
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    response
}

/// A padlock around a point, `tall` points from top to bottom: closed, or with
/// its shackle up and out of one side.
pub(crate) fn padlock(
    painter: &egui::Painter,
    middle: egui::Pos2,
    ink: Color32,
    tall: f32,
    closed: bool,
) {
    let unit = tall / 14.0;
    let at = |x: f32, y: f32| middle + vec2(x, y) * unit;
    let body = Rect::from_min_max(at(-5.2, -0.4), at(5.2, 7.0));
    painter.rect_filled(body, 1.6 * unit, ink);
    let up = if closed { -3.4 } else { -5.0 };
    let mut shackle = vec![at(-3.2, 0.0)];
    shackle.extend((0..=8_u8).map(|n| {
        let angle = std::f32::consts::PI * (1.0 + f32::from(n) / 8.0);
        at(3.2 * angle.cos(), up + 3.2 * angle.sin())
    }));
    if closed {
        shackle.push(at(3.2, 0.0));
    }
    painter.add(Shape::line(shackle, Stroke::new(1.7 * unit, ink)));
}

/// The button that ends something, with only a word on it.
pub(crate) fn main_word(ui: &mut Ui, name: &str) -> Response {
    let t = of(ui);
    let ink = if t.dark { t.deep } else { Color32::WHITE };
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), medium(13.0), ink);
    let size = vec2(text.size().x + 26.0, 34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        t.accent.lerp_to_gamma(Color32::BLACK, 0.22)
    } else {
        t.accent
    };
    ui.painter().rect_filled(rect, 9.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.ink);
        ui.painter()
            .rect_stroke(rect, 9.0, ring, StrokeKind::Outside);
    }
    let at = rect.center() - text.size() / 2.0;
    ui.painter().galley(at, text, ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response
}

/// The button for what most people came to do: there is one of these in a
/// panel, at most.
pub(crate) fn main_button(ui: &mut Ui, icon: char, name: &str) -> Response {
    let font = medium(13.0);
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font, Color32::WHITE);
    main_button_as_wide(ui, icon, name, text.size().x + 52.0)
}

/// The same, of that width.
pub(crate) fn main_button_as_wide(ui: &mut Ui, icon: char, name: &str, wide: f32) -> Response {
    main_button_drawn(ui, name, wide, |painter, sign, ink| {
        let center = egui::Align2::CENTER_CENTER;
        painter.text(sign, center, icon, icons(15.0), ink);
    })
}

/// The same, with what `draw` puts around the point it is given for a sign.
pub(crate) fn main_button_with(
    ui: &mut Ui,
    name: &str,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> Response {
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), medium(13.0), Color32::WHITE);
    main_button_drawn(ui, name, text.size().x + 52.0, draw)
}

pub(crate) fn main_button_drawn(
    ui: &mut Ui,
    name: &str,
    wide: f32,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> Response {
    let t = of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(wide, 32.0), Sense::click());
    // Words that can be read on the accent, by day and by night.
    let ink = if t.dark { t.deep } else { Color32::WHITE };
    let fill = if response.is_pointer_button_down_on() {
        t.accent.lerp_to_gamma(Color32::BLACK, 0.22)
    } else if response.hovered() {
        t.accent.lerp_to_gamma(Color32::BLACK, 0.10)
    } else {
        t.accent
    };
    let fade = if ui.is_enabled() { 1.0 } else { 0.45 };
    ui.painter()
        .rect_filled(rect, 8.0, fill.gamma_multiply(fade));
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.ink);
        ui.painter()
            .rect_stroke(rect, 8.0, ring, StrokeKind::Outside);
    }
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), medium(13.0), ink);
    // The sign and the words, together in the middle.
    let left = rect.center().x - text.size().x / 2.0 - 11.0;
    draw(ui.painter(), pos2(left + 7.0, rect.center().y), ink);
    let at = pos2(left + 22.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response
}

/// A word that is on or off, with a dot of a color before it.
pub(crate) fn chip(ui: &mut Ui, name: &str, on: bool, dot: Option<Color32>) -> Response {
    let t = of(ui);
    let font = medium(12.0);
    let text = ui.painter().layout_no_wrap(name.to_owned(), font, t.ink);
    let before = if dot.is_some() { 19.0 } else { 9.0 };
    let size = vec2(text.size().x + before + 9.0, 26.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = match (on, response.hovered()) {
        (true, _) => t.accent_soft,
        (false, true) => t.rule_strong,
        (false, false) => t.raised,
    };
    ui.painter().rect_filled(rect, 7.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(rect, 7.0, ring, StrokeKind::Inside);
    }
    if let Some(dot) = dot {
        ui.painter()
            .circle_filled(rect.left_center() + vec2(10.5, 0.0), 3.5, dot);
    }
    let at = pos2(rect.left() + before, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, t.ink);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    response
}

/// A few choices in one track, one of them chosen. Answers the one clicked.
pub(crate) fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    choices: &[(T, &str)],
    chosen: T,
) -> Option<T> {
    segmented_as_tall(ui, 28.0, choices, chosen)
}

/// How wide each of those choices is.
fn segments<T>(ui: &Ui, choices: &[(T, &str)]) -> Vec<f32> {
    let wide = |name: &str| {
        let text = ui
            .painter()
            .layout_no_wrap(name.to_owned(), medium(12.0), Color32::WHITE);
        text.size().x + 18.0
    };
    choices.iter().map(|(_, name)| wide(name)).collect()
}

/// How wide all of them are.
pub(crate) fn segmented_wide<T>(ui: &Ui, choices: &[(T, &str)]) -> f32 {
    segments(ui, choices).iter().sum::<f32>() + 4.0
}

/// The same choices, in a place that tall: the track is in its middle, and
/// all of the place is pressed.
pub(crate) fn segmented_as_tall<T: Copy + PartialEq>(
    ui: &mut Ui,
    tall: f32,
    choices: &[(T, &str)],
    chosen: T,
) -> Option<T> {
    let t = of(ui);
    let mut clicked = None;
    let widths = segments(ui, choices);
    let size = vec2(segmented_wide(ui, choices), tall);
    let (room, _) = ui.allocate_exact_size(size, Sense::hover());
    let track = Rect::from_center_size(room.center(), vec2(size.x, 28.0));
    ui.painter().rect_filled(track, 8.0, t.inset);
    let mut left = track.left() + 2.0;
    for ((value, name), width) in choices.iter().zip(widths) {
        let place = Rect::from_min_size(pos2(left, track.top() + 2.0), vec2(width, 24.0));
        left += width;
        let id = ui.scope_id().with(("segment", *name));
        // As much over and under it as there is of the place.
        let pressed = place.expand2(vec2(0.0, (tall - 28.0) / 2.0));
        let response = ui.interact(pressed, id, Sense::click());
        let on = *value == chosen;
        if on {
            let shadow = Shadow {
                offset: [0, 1],
                blur: 4,
                spread: 0,
                color: Color32::from_black_alpha(60),
            };
            ui.painter().add(shadow.as_shape(place, 6.0));
            ui.painter().rect_filled(place, 6.0, t.knob);
        }
        if response.has_focus() {
            let ring = Stroke::new(2.0, t.accent);
            ui.painter()
                .rect_stroke(place, 6.0, ring, StrokeKind::Inside);
        }
        let ink = if on || response.hovered() {
            t.ink
        } else {
            t.ink_dim
        };
        let center = egui::Align2::CENTER_CENTER;
        ui.painter()
            .text(place.center(), center, name, medium(12.0), ink);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, *name));
        if response.on_hover_cursor(CursorIcon::Default).clicked() {
            clicked = Some(*value);
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How bright a color is to the eye, from 0 to 1.
    fn light(color: Color32) -> f32 {
        let [r, g, b, _] = egui::Rgba::from(color).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[test]
    fn what_is_written_on_every_paper_can_be_read() {
        for dark in [false, true] {
            for color in Paper::ALL {
                let (fill, ink) = paper(dark, color);
                let contrast = (light(fill) + 0.05) / (light(ink) + 0.05);
                assert!(contrast > 6.0, "{color:?}, {dark}: {contrast}");
            }
        }
    }
}
