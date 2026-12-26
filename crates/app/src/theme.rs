//! Visual identity, shared with 3D New Era AI: warm neutrals, one blueprint
//! blue to point with, and technical labels set in mono.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, RichText, Stroke, TextStyle,
    Visuals, epaint::Shadow,
};

/// The colors of a theme, named by the job they do.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tokens {
    pub(crate) dark: bool,
    /// Behind everything.
    pub(crate) deep: Color32,
    /// Cards over the bench.
    pub(crate) surface: Color32,
    /// What lifts off a card.
    pub(crate) raised: Color32,
    /// What is carved into it.
    pub(crate) inset: Color32,
    pub(crate) rule: Color32,
    pub(crate) rule_strong: Color32,
    pub(crate) ink: Color32,
    pub(crate) ink_dim: Color32,
    pub(crate) ink_faint: Color32,
    pub(crate) accent: Color32,
    pub(crate) accent_soft: Color32,
    pub(crate) ok: Color32,
    pub(crate) danger: Color32,
}

const NIGHT: Tokens = Tokens {
    dark: true,
    deep: Color32::from_rgb(14, 13, 11),
    surface: Color32::from_rgb(23, 22, 19),
    raised: Color32::from_rgb(38, 36, 31),
    inset: Color32::from_rgb(15, 14, 12),
    rule: Color32::from_rgb(43, 41, 36),
    rule_strong: Color32::from_rgb(61, 58, 51),
    ink: Color32::from_rgb(241, 237, 228),
    ink_dim: Color32::from_rgb(167, 162, 149),
    ink_faint: Color32::from_rgb(126, 121, 110),
    accent: Color32::from_rgb(125, 147, 255),
    accent_soft: Color32::from_rgb(45, 48, 68),
    ok: Color32::from_rgb(92, 196, 143),
    danger: Color32::from_rgb(226, 112, 95),
};

const DAY: Tokens = Tokens {
    dark: false,
    deep: Color32::from_rgb(228, 223, 212),
    surface: Color32::from_rgb(251, 250, 246),
    raised: Color32::from_rgb(238, 234, 225),
    inset: Color32::from_rgb(243, 240, 232),
    rule: Color32::from_rgb(222, 216, 203),
    rule_strong: Color32::from_rgb(196, 189, 173),
    ink: Color32::from_rgb(22, 21, 19),
    ink_dim: Color32::from_rgb(86, 83, 76),
    ink_faint: Color32::from_rgb(112, 108, 98),
    accent: Color32::from_rgb(36, 70, 216),
    accent_soft: Color32::from_rgb(219, 222, 240),
    ok: Color32::from_rgb(31, 122, 77),
    danger: Color32::from_rgb(176, 58, 43),
};

/// The colors of whatever theme is on screen.
pub(crate) fn of(ui: &egui::Ui) -> Tokens {
    if ui.visuals().dark_mode { NIGHT } else { DAY }
}

pub(crate) fn apply(ctx: &egui::Context) {
    ctx.set_visuals_of(egui::Theme::Dark, visuals(NIGHT));
    ctx.set_visuals_of(egui::Theme::Light, visuals(DAY));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(15.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(13.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(11.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(12.5, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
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
    visuals.override_text_color = Some(t.ink);
    visuals.hyperlink_color = t.accent;
    visuals
}

/// A card floating over the bench.
pub(crate) fn card(t: Tokens) -> Frame {
    Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(1.0, t.rule))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .shadow(Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(if t.dark { 110 } else { 28 }),
        })
}

/// A technical label: mono, upper case, quiet.
pub(crate) fn note(t: Tokens, text: &str) -> RichText {
    RichText::new(text.to_uppercase())
        .font(FontId::new(10.5, FontFamily::Monospace))
        .color(t.ink_faint)
}

/// The same, as it is written: for units, where `mA` is not `MA`.
pub(crate) fn unit(t: Tokens, text: &str) -> RichText {
    figure(text, 10.5, t.ink_faint)
}

/// A number being read.
pub(crate) fn figure(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Monospace))
        .color(color)
}
