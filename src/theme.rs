//! Spark's design system: Inter, near black surfaces and the spark yellow.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, Theme,
};

pub const ACCENT: Color32 = Color32::from_rgb(255, 193, 37);
pub const INK: Color32 = Color32::from_rgb(20, 18, 10);

/// Name of the semibold font family.
pub const STRONG: &str = "strong";

/// Colors that egui's own visuals do not cover.
#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
}

impl Palette {
    pub fn of(dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        if dark {
            Self {
                background: rgb(12, 13, 17),
                sidebar: rgb(17, 18, 23),
                card: rgb(23, 25, 32),
                card_hover: rgb(29, 31, 40),
                border: rgb(39, 42, 53),
                text: rgb(236, 237, 242),
                muted: rgb(150, 153, 168),
            }
        } else {
            Self {
                background: rgb(246, 246, 248),
                sidebar: rgb(255, 255, 255),
                card: rgb(255, 255, 255),
                card_hover: rgb(250, 250, 252),
                border: rgb(224, 225, 232),
                text: rgb(24, 25, 31),
                muted: rgb(96, 99, 114),
            }
        }
    }

    pub fn current(ui: &egui::Ui) -> Self {
        Self::of(ui.visuals().dark_mode)
    }
}

pub fn strong_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG.into()))
}

/// Semibold text at a given size.
pub fn title(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text.into()).font(strong_font(size))
}

fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        (
            "inter",
            &include_bytes!("../assets/fonts/Inter-Regular.ttf")[..],
        ),
        (
            "inter-strong",
            &include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "inter".into());
    // The default fonts stay as fallback for symbols Inter lacks.
    let mut strong = proportional.clone();
    strong.insert(0, "inter-strong".into());
    fonts
        .families
        .insert(FontFamily::Name(STRONG.into()), strong);
    fonts
}

fn style(theme: Theme) -> egui::Style {
    let mut style = egui::Style {
        visuals: theme.default_visuals(),
        ..Default::default()
    };
    let dark = theme == Theme::Dark;
    let palette = Palette::of(dark);
    let touch = cfg!(any(target_os = "android", target_os = "ios"));

    style.text_styles = [
        (TextStyle::Heading, strong_font(22.0)),
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, FontId::proportional(14.0)),
        (TextStyle::Small, FontId::proportional(11.5)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();

    let visuals = &mut style.visuals;
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(palette.muted);
    visuals.panel_fill = palette.background;
    visuals.window_fill = palette.card;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.extreme_bg_color = if dark {
        Color32::from_rgb(9, 10, 13)
    } else {
        Color32::from_rgb(240, 240, 244)
    };
    visuals.faint_bg_color = palette.card;
    visuals.hyperlink_color = if dark {
        ACCENT
    } else {
        Color32::from_rgb(154, 104, 0)
    };
    visuals.selection.bg_fill = ACCENT.gamma_multiply(if dark { 0.28 } else { 0.55 });
    visuals.selection.stroke = Stroke::new(1.0, palette.text);

    let fill = if dark {
        Color32::from_rgb(33, 35, 45)
    } else {
        Color32::from_rgb(234, 235, 240)
    };
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    for (widget, fill, border) in [
        (&mut widgets.inactive, fill, Color32::TRANSPARENT),
        (
            &mut widgets.hovered,
            palette.card_hover,
            ACCENT.gamma_multiply(0.7),
        ),
        (&mut widgets.active, palette.card_hover, ACCENT),
        (&mut widgets.open, fill, palette.border),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, border);
        widget.fg_stroke = Stroke::new(1.0, palette.text);
    }
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(8);
    }

    style.animation_time = 0.18;
    let spacing = &mut style.spacing;
    spacing.button_padding = egui::vec2(12.0, if touch { 9.0 } else { 6.0 });
    spacing.item_spacing = egui::vec2(8.0, 8.0);
    spacing.window_margin = Margin::same(18);
    spacing.menu_margin = Margin::same(6);
    spacing.interact_size.y = if touch { 38.0 } else { 28.0 };
    spacing.icon_width = 18.0;
    style
}

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    for theme in [Theme::Dark, Theme::Light] {
        ctx.set_style_of(theme, style(theme));
    }
}

/// Filled button for the main action of a view.
pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(title(text, 14.0).color(INK)).fill(ACCENT)
}

/// A rounded surface that groups related content.
pub fn card(ui: &egui::Ui) -> egui::Frame {
    let palette = Palette::current(ui);
    egui::Frame::new()
        .fill(palette.card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(12)
        .inner_margin(16)
}

/// A small rounded label.
pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.16))
        .corner_radius(20)
        .inner_margin(Margin::symmetric(9, 2))
        .show(ui, |ui| {
            ui.label(title(text, 11.5).color(color));
        });
}
