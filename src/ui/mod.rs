pub(crate) mod motion;
pub mod projects;
pub mod settings;
pub mod update;

use eframe::egui::{self, Align2, Color32, CornerRadius, Sense, StrokeKind};

use crate::{
    i18n::Text,
    icons::{self, Icon},
    picker,
    theme::{self, Palette},
};

/// Widest a page gets; wider windows keep it centered.
const PAGE_WIDTH: f32 = 880.0;

/// Centers a page and keeps its lines readable.
pub(crate) fn page(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let available = ui.available_width();
    let margin = if available < 560.0 { 14.0 } else { 32.0 };
    let width = (available - 2.0 * margin).min(PAGE_WIDTH);
    ui.horizontal(|ui| {
        ui.add_space(((available - width) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.add_space(margin);
            content(ui);
            ui.add_space(margin);
        });
    });
}

pub(crate) fn header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(theme::title(title, 28.0));
    if !subtitle.is_empty() {
        ui.weak(subtitle);
    }
    ui.add_space(14.0);
}

/// A titled card that spans the page.
pub(crate) fn section(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    theme::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(theme::title(title, 16.0));
        ui.add_space(6.0);
        content(ui);
    });
    ui.add_space(6.0);
}

/// Navigation entry with an icon; `width` of zero hugs the label.
pub(crate) fn nav_item(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    width: f32,
) -> bool {
    let palette = Palette::current(ui);
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        theme::strong_font(14.0),
        Color32::PLACEHOLDER,
    );
    let width = width.max(galley.size().x + 46.0);
    let height = ui.spacing().interact_size.y + 8.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let hover = ui
        .ctx()
        .animate_bool(response.id, response.hovered() || response.has_focus());
    let painter = ui.painter();
    let chosen = ui
        .ctx()
        .animate_bool_with_time(response.id.with("chosen"), selected, 0.22);
    let fill = palette
        .card_hover
        .gamma_multiply(hover)
        .lerp_to_gamma(theme::ACCENT.gamma_multiply(0.14), chosen);
    painter.rect_filled(rect, CornerRadius::same(9), fill);
    let color = if selected || hover > 0.5 {
        palette.text
    } else {
        palette.muted
    };
    let icon_color = if selected && ui.visuals().dark_mode {
        theme::ACCENT
    } else {
        color
    };
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 19.0, rect.center().y),
        egui::Vec2::splat(16.0),
    );
    icons::paint(painter, icon_rect, icon, icon_color);
    painter.galley(
        egui::pos2(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    response.clicked()
}

/// A colored square with the initial of a name.
pub(crate) fn monogram(ui: &mut egui::Ui, name: &str, side: f32) {
    let hue = name
        .bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()))
        % 360;
    let color: Color32 = egui::ecolor::Hsva::new(hue as f32 / 360.0, 0.55, 0.75, 1.0).into();
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(side), Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(10),
        color.gamma_multiply(0.22),
        egui::Stroke::new(1.0, color.gamma_multiply(0.6)),
        StrokeKind::Inside,
    );
    let initial: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        theme::strong_font(side * 0.45),
        Palette::current(ui).text,
    );
}

/// Text field for a folder, with a button that opens the system's explorer.
pub(crate) fn folder_field(ui: &mut egui::Ui, salt: &str, value: &mut String, text: &Text) {
    let id = egui::Id::unique(("folder", salt));
    ui.horizontal(|ui| {
        if picker::AVAILABLE && ui.button(text.browse).clicked() {
            picker::request(id, picker::Kind::Folder);
            ui.data_mut(|data| data.remove::<picker::Problem>(id));
        }
        text_field(ui, value, "");
    });
    match picker::poll(ui.ctx(), id) {
        Some(Ok(path)) => {
            *value = path.display().to_string();
            ui.data_mut(|data| data.remove::<picker::Problem>(id));
            ui.ctx().request_repaint();
        }
        Some(Err(problem)) => {
            ui.data_mut(|data| data.insert_temp(id, problem));
        }
        None => {}
    }
    picker_problem(ui, id, text);
}

/// Explains why the explorer gave nothing back, until it is asked again.
pub(crate) fn picker_problem(ui: &mut egui::Ui, id: egui::Id, text: &Text) {
    if let Some(problem) = ui.data(|data| data.get_temp::<picker::Problem>(id)) {
        let message = match problem {
            picker::Problem::NeedsPermission => text.storage_permission,
            picker::Problem::Unsupported => text.unsupported_location,
            picker::Problem::NotAProject => text.err_not_project,
        };
        ui.colored_label(ui.visuals().warn_fg_color, message);
    }
}

/// A roomy single line input that fills the row.
pub(crate) fn text_field(ui: &mut egui::Ui, value: &mut String, hint: &str) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .margin(egui::Margin::symmetric(10, 7))
            .desired_width(f32::INFINITY),
    )
}
