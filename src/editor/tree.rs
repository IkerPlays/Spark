use eframe::egui;

use super::{Editor, Tab};
use crate::i18n::Text;

fn branch(editor: &mut Editor, ui: &mut egui::Ui, parent: Option<u64>, depth: usize) {
    let children: Vec<(u64, String, bool)> = editor
        .scene
        .children(parent)
        .map(|n| (n.id, n.name.clone(), n.visible))
        .collect();
    for (id, name, visible) in children {
        ui.horizontal(|ui| {
            ui.add_space(depth as f32 * 14.0);
            let mut label = egui::RichText::new(name);
            if !visible {
                label = label.weak();
            }
            if ui
                .selectable_label(editor.selected == Some(id), label)
                .clicked()
            {
                editor.selected = Some(id);
            }
        });
        if depth < 32 {
            branch(editor, ui, Some(id), depth + 1);
        }
    }
}

pub(super) fn show(editor: &mut Editor, ui: &mut egui::Ui, text: &Text) {
    ui.strong(text.scene);
    egui::ScrollArea::vertical()
        .id_salt("tree")
        .auto_shrink(false)
        .show(ui, |ui| {
            if editor.scene.nodes.is_empty() {
                ui.weak(text.empty_scene);
            }
            branch(editor, ui, None, 0);
            if editor.selected.is_some() {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui.button(text.duplicate).clicked() {
                        editor.duplicate_selected();
                    }
                    if ui.button(text.delete).clicked() {
                        editor.delete_selected();
                    }
                    if ui.button(text.focus).clicked() {
                        editor.focus_selected();
                        editor.tab = Tab::View;
                    }
                });
            }
        });
}
