use eframe::egui;

use crate::{app::SparkApp, i18n::Lang, settings::Theme};

pub fn show(app: &mut SparkApp, ui: &mut egui::Ui) {
    let text = app.settings.language.text();
    super::header(ui, text.settings, "");

    let settings = &mut app.settings;
    super::section(ui, text.language, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (lang, name) in Lang::ALL {
                ui.selectable_value(&mut settings.language, lang, name);
            }
        });
    });
    super::section(ui, text.appearance, |ui| {
        ui.weak(text.theme);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut settings.theme, Theme::Dark, text.theme_dark);
            ui.selectable_value(&mut settings.theme, Theme::Light, text.theme_light);
        });
        ui.add_space(6.0);
        ui.weak(text.ui_scale);
        ui.add(
            egui::Slider::new(&mut settings.ui_scale, 0.75..=2.0)
                .step_by(0.25)
                .suffix("×"),
        );
    });
    super::section(ui, text.general, |ui| {
        ui.weak(text.projects_dir);
        super::folder_field(ui, "projects", &mut settings.projects_dir, text);
    });
    super::section(ui, text.updates, |ui| {
        ui.label(format!("{}: {}", text.version, crate::VERSION));
        ui.checkbox(&mut app.settings.check_updates, text.check_on_start);
        let channel_changed = ui
            .checkbox(&mut app.settings.devbuilds, text.devbuilds)
            .changed();
        if ui.button(text.check_now).clicked() || channel_changed {
            app.updater.check(ui.ctx(), app.settings.devbuilds);
        }
        super::update::status(app, ui);
    });
    super::section(ui, text.about, |ui| {
        ui.label(text.about_text);
        ui.horizontal_wrapped(|ui| {
            let repo = format!("https://github.com/{}", crate::REPO);
            ui.hyperlink_to(text.source_code, &repo);
            ui.hyperlink_to(text.report_bug, format!("{repo}/issues/new"));
        });
    });
}
