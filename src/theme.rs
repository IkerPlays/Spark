//! Spark's look: dark or light surfaces with the spark yellow as accent.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme};

pub const ACCENT: Color32 = Color32::from_rgb(255, 193, 37);
const INK: Color32 = Color32::from_rgb(25, 27, 37);

fn style(theme: Theme) -> egui::Style {
    let mut style = egui::Style {
        visuals: theme.default_visuals(),
        ..Default::default()
    };
    let visuals = &mut style.visuals;
    let dark = theme == Theme::Dark;
    if dark {
        visuals.panel_fill = Color32::from_rgb(25, 27, 38);
        visuals.window_fill = Color32::from_rgb(32, 35, 52);
        visuals.extreme_bg_color = Color32::from_rgb(14, 15, 23);
        visuals.faint_bg_color = Color32::from_rgb(32, 35, 52);
        visuals.hyperlink_color = ACCENT;
        visuals.selection.bg_fill = Color32::from_rgb(104, 82, 28);
    } else {
        visuals.selection.bg_fill = Color32::from_rgb(255, 220, 130);
    }
    visuals.selection.stroke = Stroke::new(1.0, if dark { Color32::WHITE } else { INK });
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(6);
    }
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);

    let touch = cfg!(any(target_os = "android", target_os = "ios"));
    style.spacing.button_padding = egui::vec2(10.0, if touch { 8.0 } else { 4.0 });
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    if touch {
        style.spacing.interact_size.y = 36.0;
    }
    style
}

pub fn install(ctx: &egui::Context) {
    for theme in [Theme::Dark, Theme::Light] {
        ctx.set_style_of(theme, style(theme));
    }
}

/// Filled button for the main action of a view.
pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(INK).strong()).fill(ACCENT)
}
