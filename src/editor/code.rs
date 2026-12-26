//! Plain code view for one script file.

use std::{fs, io, path::Path};

use eframe::egui;

use super::{highlight, Editor};
use crate::{i18n::Text, script, theme};

/// Larger files are not something a person wrote by hand.
const LIMIT: u64 = 256 * 1024;

pub(super) struct CodeFile {
    pub name: String,
    pub text: String,
    saved: String,
    problem: Option<String>,
}

pub(super) fn read(dir: &Path, name: &str) -> io::Result<String> {
    if !script::valid_name(name) {
        return Err(io::Error::other(format!("invalid script name: {name}")));
    }
    let path = dir.join("scripts").join(name);
    if fs::metadata(&path)?.len() > LIMIT {
        return Err(io::Error::other(format!("{name} is too large")));
    }
    fs::read_to_string(path)
}

impl CodeFile {
    pub fn open(dir: &Path, name: &str) -> io::Result<Self> {
        let (text, saved) = match read(dir, name) {
            Ok(text) => (text.clone(), text),
            // A new script stays unsaved until the first save.
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                (script::TEMPLATE.to_string(), String::new())
            }
            Err(err) => return Err(err),
        };
        let problem = script::syntax_error(&text);
        Ok(Self {
            name: name.to_string(),
            text,
            saved,
            problem,
        })
    }

    pub fn dirty(&self) -> bool {
        self.text != self.saved
    }

    pub fn save(&mut self, dir: &Path) -> io::Result<()> {
        if !self.dirty() {
            return Ok(());
        }
        fs::create_dir_all(dir.join("scripts"))?;
        fs::write(dir.join("scripts").join(&self.name), &self.text)?;
        self.saved = self.text.clone();
        Ok(())
    }
}

pub(super) fn show(editor: &mut Editor, ui: &mut egui::Ui, text: &Text) {
    let Some(code) = &mut editor.code else {
        return;
    };
    let mut close = false;
    ui.horizontal(|ui| {
        close = ui.button(format!("< {}", text.scene)).clicked();
        ui.strong(&code.name);
        if code.dirty() {
            ui.colored_label(theme::ACCENT, "*");
        }
    });
    for names in [highlight::WRITABLE, highlight::READABLE] {
        ui.add(egui::Label::new(egui::RichText::new(names).monospace().small().weak()).wrap());
    }
    if let Some(problem) = &code.problem {
        ui.colored_label(ui.visuals().error_fg_color, problem);
    }
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, _wrap: f32| {
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let job = highlight::layout(buffer.as_str(), font, ui.visuals());
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let edit = egui::TextEdit::multiline(&mut code.text)
            .code_editor()
            .layouter(&mut layouter)
            .desired_width(f32::INFINITY)
            .desired_rows(24);
        if ui.add(edit).changed() {
            code.problem = script::syntax_error(&code.text);
        }
    });
    if close {
        match code.save(&editor.dir) {
            Ok(()) => {
                editor.code = None;
                editor.refresh_files();
            }
            Err(err) => editor.error = Some(err.to_string()),
        }
    }
}
