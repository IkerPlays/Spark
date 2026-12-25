use eframe::egui;

use crate::{app::SparkApp, i18n::Lang, settings::Theme};

pub fn show(app: &mut SparkApp, ui: &mut egui::Ui) {
    let text = app.settings.language.text();
    let settings = &mut app.settings;

    ui.heading(text.settings);
    ui.add_space(8.0);

    ui.label(text.language);
    ui.horizontal(|ui| {
        ui.radio_value(&mut settings.language, Lang::En, "English");
        ui.radio_value(&mut settings.language, Lang::Es, "Español");
    });
    ui.add_space(8.0);

    ui.label(text.theme);
    ui.horizontal(|ui| {
        ui.radio_value(&mut settings.theme, Theme::Dark, text.theme_dark);
        ui.radio_value(&mut settings.theme, Theme::Light, text.theme_light);
    });
    ui.add_space(8.0);

    ui.label(text.ui_scale);
    ui.add(
        egui::Slider::new(&mut settings.ui_scale, 0.75..=2.0)
            .step_by(0.25)
            .suffix("×"),
    );
    ui.add_space(8.0);

    ui.label(text.projects_dir);
    super::folder_field(ui, &mut settings.projects_dir, text.browse);

    ui.add_space(16.0);
    ui.separator();
    ui.heading(text.updates);
    ui.label(format!("{}: {}", text.version, crate::VERSION));
    ui.checkbox(&mut settings.check_updates, text.check_on_start);
    let channel_changed = ui
        .checkbox(&mut settings.devbuilds, text.devbuilds)
        .changed();
    let devbuilds = settings.devbuilds;
    if ui.button(text.check_now).clicked() || channel_changed {
        app.updater.check(ui.ctx(), devbuilds);
    }
    super::update::status(app, ui);

    ui.add_space(16.0);
    ui.separator();
    ui.heading(text.about);
    ui.label(text.about_text);
    ui.horizontal_wrapped(|ui| {
        let repo = format!("https://github.com/{}", crate::REPO);
        ui.hyperlink_to(text.source_code, &repo);
        ui.hyperlink_to(text.report_bug, format!("{repo}/issues/new"));
    });
}
