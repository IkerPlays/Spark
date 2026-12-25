pub mod projects;
pub mod settings;
pub mod update;

use eframe::egui;

/// Text field for a folder, with a native folder picker on desktop.
pub(crate) fn folder_field(ui: &mut egui::Ui, value: &mut String, browse_label: &str) {
    ui.horizontal(|ui| {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if ui.button(browse_label).clicked() {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                *value = dir.display().to_string();
            }
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let _ = browse_label;
        ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY));
    });
}
