use eframe::egui;

use super::{Editor, SceneDialog, Tab};
use crate::{
    i18n::Text,
    icons::{self, Icon},
    scene::{Kind, MAIN_SCENE},
    theme,
};

fn icon(kind: Kind) -> Icon {
    match kind {
        Kind::Empty => Icon::Group,
        Kind::Rectangle => Icon::Rectangle,
        Kind::Circle => Icon::Circle,
        Kind::Text => Icon::Text,
        Kind::Sprite => Icon::Sprite,
        Kind::Cylinder => Icon::Cylinder,
        Kind::Cone => Icon::Cone,
        Kind::Torus => Icon::Torus,
        Kind::Model => Icon::Model,
        Kind::Light => Icon::Light,
        Kind::Camera => Icon::Camera,
        Kind::Instance => Icon::Group,
        Kind::Particles => Icon::Particles,
    }
}

fn branch(editor: &mut Editor, ui: &mut egui::Ui, parent: Option<u64>, depth: usize) {
    let children: Vec<(u64, String, bool, Kind)> = editor
        .scene
        .children(parent)
        .map(|n| (n.id, n.name.clone(), n.visible, n.kind))
        .collect();
    for (id, name, visible, kind) in children {
        ui.horizontal(|ui| {
            ui.add_space(depth as f32 * 14.0);
            let height = ui.spacing().interact_size.y;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(15.0, height), egui::Sense::hover());
            let rect = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(15.0));
            let color = theme::Palette::current(ui).muted;
            icons::paint(ui.painter(), rect, icon(kind), color);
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
    ui.label(theme::title(text.scene, 14.0));
    let shown = editor.scene_name.clone();
    let mut chosen = shown.clone();
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("scene")
            .selected_text(&chosen)
            .show_ui(ui, |ui| {
                for name in editor.scenes() {
                    ui.selectable_value(&mut chosen, name.clone(), name);
                }
            });
        if ui.button("+").on_hover_text(text.new_scene).clicked() {
            editor.new_scene();
        }
        ui.menu_button(text.more, |ui| {
            if ui.button(text.duplicate).clicked() {
                editor.duplicate_scene();
            }
            // Games start in the main scene, so it stays.
            if editor.scene_name != MAIN_SCENE {
                if ui.button(text.rename).clicked() {
                    editor.scene_dialog = Some(SceneDialog::Rename(editor.scene_name.clone()));
                }
                if ui.button(text.delete).clicked() {
                    editor.scene_dialog = Some(SceneDialog::Delete);
                }
            }
        });
    });
    if chosen != shown && editor.scene_name == shown {
        editor.open_scene(&chosen);
    }
    ui.add_space(4.0);
    egui::ScrollArea::vertical()
        .id_salt("tree")
        .auto_shrink(false)
        .show(ui, |ui| {
            if editor.scene.nodes.is_empty() {
                ui.weak(text.empty_scene);
            }
            branch(editor, ui, None, 0);
            if editor.selected.is_some() || !editor.clipboard.is_empty() {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if !editor.clipboard.is_empty() && ui.button(text.paste).clicked() {
                        editor.paste();
                    }
                    if editor.selected.is_none() {
                        return;
                    }
                    if ui.button(text.copy).clicked() {
                        editor.copy_selected(ui.ctx());
                    }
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
