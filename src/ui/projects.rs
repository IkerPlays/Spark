use std::path::PathBuf;

use eframe::egui;

use crate::{
    app::SparkApp,
    i18n::Text,
    project::{self, Project, ProjectError, Template},
    settings::Sort,
    system, theme,
};

fn template_name(template: Template, text: &Text) -> &'static str {
    match template {
        Template::Empty => text.template_empty,
        Template::Game2D => text.template_2d,
        Template::Game3D => text.template_3d,
    }
}

fn error_message(error: &ProjectError, text: &Text) -> String {
    match error {
        ProjectError::InvalidName => text.err_name.to_string(),
        ProjectError::FolderNotEmpty => text.err_not_empty.to_string(),
        ProjectError::NotAProject => text.err_not_project.to_string(),
        ProjectError::Io(detail) => format!("{}: {detail}", text.err_io),
    }
}

pub fn show(app: &mut SparkApp, ui: &mut egui::Ui) {
    let text = app.settings.language.text();

    if let Some(error) = &app.error {
        ui.colored_label(ui.visuals().error_fg_color, error_message(error, text));
    }

    if app.open_project.is_some() {
        opened(app, ui, text);
    } else if app.new_project.is_some() {
        new_project_form(app, ui, text);
    } else {
        list(app, ui, text);
    }
}

fn opened(app: &mut SparkApp, ui: &mut egui::Ui, text: &Text) {
    let Some((dir, loaded)) = &app.open_project else {
        return;
    };
    ui.heading(&loaded.name);
    ui.label(format!(
        "{}: {}",
        text.template,
        template_name(loaded.template, text)
    ));
    ui.label(format!("{}: {}", text.folder, dir.display()));
    ui.add_space(12.0);
    ui.label(text.editor_soon);
    ui.add_space(12.0);
    if ui.button(text.close_project).clicked() {
        app.open_project = None;
    }
}

fn new_project_form(app: &mut SparkApp, ui: &mut egui::Ui, text: &Text) {
    let Some(form) = &mut app.new_project else {
        return;
    };
    let (mut submit, mut cancel) = (false, false);

    ui.heading(text.new_project);
    ui.add_space(8.0);
    ui.label(text.project_name);
    ui.add(egui::TextEdit::singleline(&mut form.name).desired_width(f32::INFINITY));
    ui.add_space(8.0);
    ui.label(text.location);
    super::folder_field(ui, &mut form.location, text.browse);
    ui.add_space(8.0);
    ui.label(text.template);
    ui.horizontal_wrapped(|ui| {
        for template in [Template::Empty, Template::Game2D, Template::Game3D] {
            ui.radio_value(&mut form.template, template, template_name(template, text));
        }
    });
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        let ready = !form.name.trim().is_empty() && !form.location.trim().is_empty();
        submit = ui.add_enabled(ready, theme::primary(text.create)).clicked();
        cancel = ui.button(text.cancel).clicked();
    });

    if submit {
        let parent = app.paths.decode(form.location.trim());
        match project::create(&parent, &form.name, form.template) {
            Ok(dir) => app.open(dir),
            Err(err) => app.error = Some(err),
        }
    } else if cancel {
        app.new_project = None;
        app.error = None;
    }
}

/// A registered project as shown in the list.
struct Entry {
    stored: String,
    dir: PathBuf,
    loaded: Option<Project>,
}

impl Entry {
    fn name(&self) -> String {
        match &self.loaded {
            Some(project) => project.name.clone(),
            None => self
                .dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }
}

fn entries(app: &SparkApp) -> Vec<Entry> {
    let query = app.search.trim().to_lowercase();
    let mut entries: Vec<Entry> = app
        .settings
        .projects
        .iter()
        .map(|stored| {
            let dir = app.paths.decode(stored);
            let loaded = project::load(&dir).ok();
            Entry {
                stored: stored.clone(),
                dir,
                loaded,
            }
        })
        .filter(|e| e.name().to_lowercase().contains(&query))
        .collect();
    if app.settings.sort == Sort::Name {
        entries.sort_by_key(|e| e.name().to_lowercase());
    }
    entries
}

fn list(app: &mut SparkApp, ui: &mut egui::Ui, text: &Text) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(theme::primary(format!("+ {}", text.new_project)))
            .clicked()
        {
            app.start_new_project();
        }
        if ui.button(text.import_project).clicked() {
            app.import_path = Some(app.settings.projects_dir.clone());
            app.error = None;
        }
    });

    let mut open = None;
    let mut remove = None;

    if let Some(path) = &mut app.import_path {
        let mut cancel = false;
        ui.group(|ui| {
            ui.label(text.location);
            super::folder_field(ui, path, text.browse);
            ui.horizontal(|ui| {
                if ui.button(text.open).clicked() {
                    open = Some(app.paths.decode(path.trim()));
                }
                cancel = ui.button(text.cancel).clicked();
            });
        });
        if cancel {
            app.import_path = None;
            app.error = None;
        }
    }

    ui.add_space(8.0);
    if app.settings.projects.is_empty() {
        ui.label(text.no_projects);
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.search)
                    .hint_text(text.search)
                    .desired_width(240.0),
            );
            ui.selectable_value(&mut app.settings.sort, Sort::Recent, text.sort_recent);
            ui.selectable_value(&mut app.settings.sort, Sort::Name, text.sort_name);
        });
        ui.add_space(4.0);
    }

    let entries = entries(app);
    if entries.is_empty() && !app.settings.projects.is_empty() {
        ui.label(text.no_match);
    }
    for entry in &entries {
        egui::Frame::group(ui.style())
            .fill(ui.visuals().faint_bg_color)
            .inner_margin(10)
            .corner_radius(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(entry.name()).size(17.0).strong());
                    match &entry.loaded {
                        Some(p) => ui.weak(template_name(p.template, text)),
                        None => ui.colored_label(ui.visuals().warn_fg_color, text.missing),
                    };
                });
                ui.weak(entry.dir.display().to_string());
                ui.horizontal_wrapped(|ui| {
                    let openable = entry.loaded.is_some();
                    if ui
                        .add_enabled(openable, egui::Button::new(text.open))
                        .clicked()
                    {
                        open = Some(entry.dir.clone());
                    }
                    if system::CAN_REVEAL
                        && ui
                            .add_enabled(openable, egui::Button::new(text.show_folder))
                            .clicked()
                    {
                        if let Err(err) = system::reveal(&entry.dir) {
                            app.error = Some(err.into());
                        }
                    }
                    if ui.button(text.remove).clicked() {
                        remove = Some(entry.stored.clone());
                    }
                });
            });
    }

    ui.add_space(8.0);
    if system::CAN_REVEAL {
        ui.weak(text.shortcuts);
    }

    if let Some(stored) = remove {
        app.settings.projects.retain(|p| p != &stored);
    }
    if let Some(dir) = open {
        app.open(dir);
    }
}
