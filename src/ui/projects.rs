use std::path::PathBuf;

use eframe::egui;

use crate::{
    app::SparkApp,
    i18n::Text,
    picker,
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

    if app.new_project.is_some() {
        new_project_form(app, ui, text);
    } else {
        list(app, ui, text);
    }
}

fn new_project_form(app: &mut SparkApp, ui: &mut egui::Ui, text: &Text) {
    let Some(form) = &mut app.new_project else {
        return;
    };
    let (mut submit, mut cancel) = (false, false);

    super::header(ui, text.new_project, "");
    theme::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(theme::title(text.project_name, 14.0));
        super::text_field(ui, &mut form.name, "");
        ui.add_space(10.0);
        ui.label(theme::title(text.location, 14.0));
        super::folder_field(ui, "location", &mut form.location, text);
        ui.add_space(10.0);
        ui.label(theme::title(text.template, 14.0));
        ui.horizontal_wrapped(|ui| {
            for template in [Template::Empty, Template::Game2D, Template::Game3D] {
                ui.selectable_value(&mut form.template, template, template_name(template, text));
            }
        });
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            let ready = !form.name.trim().is_empty() && !form.location.trim().is_empty();
            submit = ui.add_enabled(ready, theme::primary(text.create)).clicked();
            cancel = ui.button(text.cancel).clicked();
        });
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
    super::header(ui, text.projects, text.tagline);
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
        ui.add_space(6.0);
        super::section(ui, text.import_project, |ui| {
            super::folder_field(ui, "import", path, text);
            let file = egui::Id::unique("project-file");
            if picker::AVAILABLE && ui.button(text.choose_project_file).clicked() {
                picker::request(file, picker::Kind::ProjectFile);
            }
            match picker::poll(ui.ctx(), file) {
                // Opening the file means opening the folder it is in.
                Some(Ok(path)) if path.file_name().is_some_and(|n| n == "project.spark") => {
                    open = path.parent().map(PathBuf::from);
                }
                Some(Ok(_)) => app.error = Some(ProjectError::NotAProject),
                Some(Err(problem)) => {
                    ui.data_mut(|data| data.insert_temp(file, problem));
                }
                None => {}
            }
            super::picker_problem(ui, file, text);
            ui.horizontal(|ui| {
                if ui.add(theme::primary(text.open)).clicked() {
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

    ui.add_space(12.0);
    if app.settings.projects.is_empty() {
        theme::card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(28.0);
                super::monogram(ui, "+", 56.0);
                ui.add_space(8.0);
                ui.label(text.no_projects);
                ui.add_space(28.0);
            });
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.search)
                    .hint_text(text.search)
                    .margin(egui::Margin::symmetric(10, 6))
                    .desired_width(260.0),
            );
            ui.selectable_value(&mut app.settings.sort, Sort::Recent, text.sort_recent);
            ui.selectable_value(&mut app.settings.sort, Sort::Name, text.sort_name);
        });
        ui.add_space(6.0);
    }

    let entries = entries(app);
    if entries.is_empty() && !app.settings.projects.is_empty() {
        ui.weak(text.no_match);
    }
    for (index, entry) in entries.iter().enumerate() {
        // Cards arrive one after another; long lists do not keep the user waiting.
        let shown = super::motion::progress(ui, index.min(8) as f32 * 0.05);
        ui.scope(|ui| {
            ui.multiply_opacity(shown);
            card(app, ui, text, entry, &mut open, &mut remove);
        });
    }

    ui.add_space(10.0);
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

/// One project of the list. Clicking its name or initial opens it too.
fn card(
    app: &mut SparkApp,
    ui: &mut egui::Ui,
    text: &Text,
    entry: &Entry,
    open: &mut Option<PathBuf>,
    remove: &mut Option<String>,
) {
    let openable = entry.loaded.is_some();
    let shown = theme::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            super::monogram(ui, &entry.name(), 46.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal_wrapped(|ui| {
                    let name = egui::Label::new(theme::title(entry.name(), 17.0))
                        .sense(egui::Sense::click());
                    if ui.add(name).clicked() && openable {
                        *open = Some(entry.dir.clone());
                    }
                    let muted = theme::Palette::current(ui).muted;
                    match &entry.loaded {
                        Some(p) => theme::chip(ui, template_name(p.template, text), muted),
                        None => theme::chip(ui, text.missing, ui.visuals().warn_fg_color),
                    }
                });
                ui.add(
                    egui::Label::new(egui::RichText::new(entry.dir.display().to_string()).weak())
                        .truncate(),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(openable, theme::primary(text.open))
                        .clicked()
                    {
                        *open = Some(entry.dir.clone());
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
                        *remove = Some(entry.stored.clone());
                    }
                });
            });
        });
    });
    let id = egui::Id::unique(("project", &entry.stored));
    super::motion::hover_glow(ui, shown.response.rect, id);
}
