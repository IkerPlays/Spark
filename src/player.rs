//! Runs an exported game, without the editor or the updater.

use std::path::PathBuf;

use eframe::egui;

use crate::{editor::Game, i18n::Lang};

pub struct PlayerApp {
    game: Result<Game, String>,
}

impl PlayerApp {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: PathBuf) -> Self {
        crate::render3d::install(cc);
        Self {
            game: Game::load(dir),
        }
    }
}

impl eframe::App for PlayerApp {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let text = Lang::system().text();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root, |ui| match &mut self.game {
                Ok(game) => game.show(ui, text),
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, error.as_str());
                }
            });
    }
}
