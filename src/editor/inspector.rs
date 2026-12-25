use eframe::egui::{self, DragValue};

use super::Editor;
use crate::{
    i18n::Text,
    scene::{Body, Kind},
    script::EXTENSION,
};

fn number(ui: &mut egui::Ui, label: &str, value: &mut f32, speed: f32) {
    ui.label(label);
    ui.add(DragValue::new(value).speed(speed).max_decimals(2));
    ui.end_row();
}

/// A safe file name based on the node name.
fn script_name(node: &str) -> String {
    let stem: String = node
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
        .take(20)
        .collect();
    let stem = stem.trim().replace(' ', "_").to_lowercase();
    let stem = if stem.is_empty() { "script" } else { &stem };
    format!("{stem}{EXTENSION}")
}

pub(super) fn show(editor: &mut Editor, ui: &mut egui::Ui, text: &Text) {
    ui.strong(text.inspector);
    let Some(id) = editor.selected.filter(|id| editor.scene.get(*id).is_some()) else {
        ui.weak(text.nothing_selected);
        return;
    };

    // Possible parents: every node outside the selected subtree.
    let below = editor.scene.subtree(id);
    let parents: Vec<(u64, String)> = editor
        .scene
        .nodes
        .iter()
        .filter(|n| !below.contains(&n.id))
        .map(|n| (n.id, n.name.clone()))
        .collect();
    let current = editor.scene.get(id).and_then(|n| n.parent);
    let mut parent = current;
    let mut open_script = None;

    egui::ScrollArea::vertical()
        .id_salt("inspector")
        .auto_shrink(false)
        .show(ui, |ui| {
            let Some(node) = editor.scene.get_mut(id) else {
                return;
            };
            egui::Grid::new("properties").num_columns(2).show(ui, |ui| {
                ui.label(text.name);
                ui.add(egui::TextEdit::singleline(&mut node.name).desired_width(150.0));
                ui.end_row();

                ui.label(text.parent);
                let name_of = |id: Option<u64>| {
                    id.and_then(|id| parents.iter().find(|p| p.0 == id))
                        .map_or(text.none, |p| p.1.as_str())
                };
                egui::ComboBox::from_id_salt("parent")
                    .selected_text(name_of(parent))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut parent, None, text.none);
                        for (other, name) in &parents {
                            ui.selectable_value(&mut parent, Some(*other), name);
                        }
                    });
                ui.end_row();

                ui.label(text.visible);
                ui.checkbox(&mut node.visible, "");
                ui.end_row();

                number(ui, "X", &mut node.x, 1.0);
                number(ui, "Y", &mut node.y, 1.0);
                number(ui, text.rotation, &mut node.rotation, 1.0);
                number(ui, text.scale, &mut node.scale, 0.01);
                node.scale = node.scale.max(0.01);

                ui.label(text.script);
                if node.script.is_empty() {
                    if ui.button(text.new_script).clicked() {
                        node.script = script_name(&node.name);
                        open_script = Some(node.script.clone());
                    }
                } else {
                    ui.horizontal(|ui| {
                        if ui.button(&node.script).clicked() {
                            open_script = Some(node.script.clone());
                        }
                        if ui.small_button("x").on_hover_text(text.delete).clicked() {
                            node.script.clear();
                        }
                    });
                }
                ui.end_row();

                if node.kind != Kind::Empty {
                    if node.kind == Kind::Text {
                        ui.label(text.kind_text);
                        ui.add(egui::TextEdit::singleline(&mut node.text).desired_width(150.0));
                        ui.end_row();
                        number(ui, text.size, &mut node.height, 1.0);
                    } else {
                        number(ui, text.width, &mut node.width, 1.0);
                        if node.kind == Kind::Rectangle {
                            number(ui, text.height, &mut node.height, 1.0);
                        }
                    }
                    let bodies = [
                        (Body::None, text.none),
                        (Body::Static, text.body_static),
                        (Body::Dynamic, text.body_dynamic),
                        (Body::Player, text.body_player),
                    ];
                    ui.label(text.physics);
                    egui::ComboBox::from_id_salt("body")
                        .selected_text(bodies.iter().find(|b| b.0 == node.body).map_or("", |b| b.1))
                        .show_ui(ui, |ui| {
                            for (body, label) in bodies {
                                ui.selectable_value(&mut node.body, body, label);
                            }
                        });
                    ui.end_row();
                    node.width = node.width.clamp(1.0, 10_000.0);
                    node.height = node.height.clamp(1.0, 10_000.0);
                    ui.label(text.color);
                    ui.color_edit_button_srgb(&mut node.color);
                    ui.end_row();
                }
            });
        });

    if parent != current {
        editor.scene.reparent(id, parent);
    }
    if let Some(name) = open_script {
        editor.open_script(&name);
    }
}
