use eframe::egui;

use crate::{
    app::SparkApp,
    updater::{State, BINARY_ASSET},
};

pub fn status(app: &mut SparkApp, ui: &mut egui::Ui) {
    let text = app.settings.language.text();
    match app.updater.state() {
        State::Idle => {}
        State::Checking => {
            ui.label(text.checking);
        }
        State::UpToDate => {
            ui.label(text.up_to_date);
        }
        State::Available(release) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{} {}", text.available, release.tag_name));
                ui.hyperlink_to(text.release_notes, &release.html_url);
                if BINARY_ASSET.is_some() {
                    if ui.button(text.install).clicked() {
                        app.updater.install(ui.ctx(), release.clone());
                    }
                } else {
                    ui.hyperlink_to(text.download, &release.html_url);
                }
            });
        }
        State::Installing => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(text.installing);
            });
        }
        State::Installed => {
            ui.horizontal_wrapped(|ui| {
                ui.label(text.restart_needed);
                if ui.button(text.restart).clicked() {
                    restart(ui.ctx());
                }
            });
        }
        State::Failed(err) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("{} {err}", text.update_failed),
            );
        }
    }
}

fn restart(ctx: &egui::Context) {
    if let Ok(mut exe) = std::env::current_exe() {
        // Linux marks the replaced binary's old path as deleted.
        if let Some(path) = exe.to_str().and_then(|p| p.strip_suffix(" (deleted)")) {
            exe = path.into();
        }
        if std::process::Command::new(exe).spawn().is_ok() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
