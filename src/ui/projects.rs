use eframe::egui;

use crate::{
    app::{NewProject, SparkApp},
    i18n::Text,
    project::{self, ProjectError, Template},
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
    ui.label(format!("{}: {}", text.template, template_name(loaded.template, text)));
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
        submit = ui.add_enabled(ready, egui::Button::new(text.create)).clicked();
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

fn list(app: &mut SparkApp, ui: &mut egui::Ui, text: &Text) {
    ui.horizontal_wrapped(|ui| {
        if ui.button(format!("+ {}", text.new_project)).clicked() {
            app.new_project = Some(NewProject {
                name: String::new(),
                location: app.settings.projects_dir.clone(),
                template: Template::default(),
            });
            app.import_path = None;
            app.error = None;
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
    }
    for stored in &app.settings.projects {
        let dir = app.paths.decode(stored);
        let loaded = project::load(&dir);
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            match &loaded {
                Ok(p) => {
                    ui.strong(&p.name);
                    ui.label(template_name(p.template, text));
                }
                Err(_) => {
                    ui.colored_label(ui.visuals().warn_fg_color, text.missing);
                }
            }
            ui.weak(dir.display().to_string());
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(loaded.is_ok(), egui::Button::new(text.open)).clicked() {
                    open = Some(dir.clone());
                }
                if ui.button(text.remove).clicked() {
                    remove = Some(stored.clone());
                }
            });
        });
    }

    if let Some(stored) = remove {
        app.settings.projects.retain(|p| p != &stored);
    }
    if let Some(dir) = open {
        app.open(dir);
    }
}
