use std::path::PathBuf;

use eframe::egui;

use crate::{
    editor::{Editor, Outcome},
    i18n::Text,
    icons::Icon,
    paths::Paths,
    project::{self, ProjectError, Template},
    settings::{Settings, Theme},
    theme::{self, Palette},
    ui,
    updater::{State, Updater},
};

/// Window width from which navigation sits on the side.
const SIDEBAR_FROM: f32 = 720.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Projects,
    Settings,
}

/// State of the "new project" form.
pub struct NewProject {
    pub name: String,
    pub location: String,
    pub template: Template,
}

pub struct SparkApp {
    pub paths: Paths,
    pub settings: Settings,
    pub page: Page,
    pub new_project: Option<NewProject>,
    pub import_path: Option<String>,
    /// The project being renamed or about to be deleted.
    pub dialog: Option<ui::projects::Dialog>,
    pub editor: Option<Editor>,
    pub error: Option<ProjectError>,
    pub updater: Updater,
    pub search: String,
    logo: egui::TextureHandle,
    saved: String,
}

fn fingerprint(settings: &Settings) -> String {
    toml::to_string(settings).unwrap_or_default()
}

fn load_logo(ctx: &egui::Context) -> egui::TextureHandle {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("assets/icon.png is a valid PNG");
    let size = [icon.width as usize, icon.height as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
    ctx.load_texture("logo", image, egui::TextureOptions::LINEAR)
}

impl SparkApp {
    pub fn start_new_project(&mut self) {
        self.page = Page::Projects;
        self.import_path = None;
        self.error = None;
        self.new_project = Some(NewProject {
            name: String::new(),
            location: self.settings.projects_dir.clone(),
            template: Template::default(),
        });
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
            self.start_new_project();
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.new_project = None;
            self.import_path = None;
            self.error = None;
        }
    }

    pub fn new(cc: &eframe::CreationContext<'_>, paths: Paths) -> Self {
        let mut settings = Settings::load(&paths.config);
        if settings.projects_dir.is_empty() {
            settings.projects_dir = paths.encode(&paths.default_projects);
        }
        let updater = Updater::default();
        if settings.check_updates {
            updater.check(&cc.egui_ctx, settings.devbuilds);
        }
        let saved = fingerprint(&settings);
        theme::install(&cc.egui_ctx);
        crate::render3d::install(cc);
        let logo = load_logo(&cc.egui_ctx);
        Self {
            paths,
            settings,
            page: Page::Projects,
            new_project: None,
            import_path: None,
            dialog: None,
            editor: None,
            error: None,
            updater,
            search: String::new(),
            logo,
            saved,
        }
    }

    pub fn open(&mut self, dir: PathBuf) {
        match project::load(&dir) {
            Ok(loaded) => {
                self.settings.remember(self.paths.encode(&dir));
                self.editor = Some(Editor::open(dir, loaded));
                self.new_project = None;
                self.import_path = None;
                self.error = None;
            }
            Err(err) => self.error = Some(err),
        }
    }

    fn apply_appearance(&self, ctx: &egui::Context) {
        ctx.set_theme(match self.settings.theme {
            Theme::Dark => egui::Theme::Dark,
            Theme::Light => egui::Theme::Light,
        });
        // Applying the scale while the slider is dragged would move it under the pointer.
        if !ctx.input(|i| i.pointer.any_down()) {
            ctx.set_zoom_factor(self.settings.ui_scale);
        }
    }

    fn brand(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(egui::Image::new((self.logo.id(), egui::Vec2::splat(30.0))).corner_radius(8));
            ui.label(theme::title("Spark", 20.0));
        });
    }

    fn navigation(&mut self, ui: &mut egui::Ui, text: &Text, width: f32) {
        for (page, icon, label) in [
            (Page::Projects, Icon::Folder, text.projects),
            (Page::Settings, Icon::Gear, text.settings),
        ] {
            if ui::nav_item(ui, icon, label, self.page == page, width) {
                self.page = page;
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, text: &Text) {
        ui.add_space(4.0);
        self.brand(ui);
        ui.add_space(14.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        let width = ui.available_width();
        self.navigation(ui, text, width);
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.weak(format!("v.{}", crate::VERSION));
            ui.hyperlink_to(
                text.source_code,
                format!("https://github.com/{}", crate::REPO),
            );
        });
    }

    fn save_if_changed(&mut self) {
        let current = fingerprint(&self.settings);
        if current != self.saved {
            match self.settings.save(&self.paths.config) {
                Ok(()) => self.saved = current,
                Err(err) => self.error = Some(err.into()),
            }
        }
    }
}

impl eframe::App for SparkApp {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.apply_appearance(root.ctx());
        let text = self.settings.language.text();
        if let Some(editor) = &mut self.editor {
            if editor.show(root, text) == Outcome::Close {
                self.editor = None;
            }
            self.save_if_changed();
            return;
        }
        self.shortcuts(root.ctx());
        let palette = Palette::of(root.visuals().dark_mode);
        let frame = |fill| egui::Frame::new().fill(fill).inner_margin(12);

        if root.available_width() >= SIDEBAR_FROM {
            egui::Panel::left("navigation")
                .resizable(false)
                .exact_size(214.0)
                .frame(frame(palette.sidebar))
                .show(root, |ui| self.sidebar(ui, text));
        } else {
            egui::Panel::top("navigation")
                .frame(frame(palette.sidebar))
                .show(root, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        self.brand(ui);
                        self.navigation(ui, text, 0.0);
                    });
                });
        }

        let update_pending = matches!(
            self.updater.state(),
            State::Available(_) | State::Installing | State::Installed | State::Ready(_)
        );
        if update_pending && self.page != Page::Settings {
            egui::Panel::bottom("update")
                .frame(frame(palette.card))
                .show(root, |ui| ui::update::status(self, ui));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.background))
            .show(root, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui::page(ui, |ui| {
                            let form = self.new_project.is_some();
                            ui::motion::enter(ui, (self.page as u8, form));
                            match self.page {
                                Page::Projects => ui::projects::show(self, ui),
                                Page::Settings => ui::settings::show(self, ui),
                            }
                        });
                    });
            });

        self.save_if_changed();
    }
}
