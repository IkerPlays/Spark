use eframe::egui::{self, DragValue};

use super::Editor;
use crate::{
    i18n::Text,
    scene::{Body, Kind},
    script::EXTENSION,
    system, theme,
};

/// Heading of a group of properties.
fn group(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    theme::card(ui).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(theme::title(title, 12.0).color(theme::Palette::current(ui).muted));
        egui::Grid::new(title)
            .num_columns(2)
            .min_col_width(74.0)
            .show(ui, content);
    });
}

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
    ui.label(theme::title(text.inspector, 14.0));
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
    let mut import_image = false;
    let space = editor.is_3d();
    let images = editor.images();

    egui::ScrollArea::vertical()
        .id_salt("inspector")
        .auto_shrink(false)
        .show(ui, |ui| {
            let Some(node) = editor.scene.get_mut(id) else {
                return;
            };
            group(ui, text.node_section, |ui| {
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
            });
            group(ui, text.transform, |ui| {
                number(ui, "X", &mut node.x, 1.0);
                number(ui, "Y", &mut node.y, 1.0);
                if space {
                    number(ui, "Z", &mut node.z, 1.0);
                }
                number(ui, text.rotation, &mut node.rotation, 1.0);
                number(ui, text.scale, &mut node.scale, 0.01);
                node.scale = node.scale.max(0.01);
            });
            group(ui, text.behavior, |ui| {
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

                ui.label(text.camera_follows);
                ui.checkbox(&mut node.follow, "");
                ui.end_row();

                if node.kind != Kind::Empty {
                    let bodies = [
                        (Body::None, text.none),
                        (Body::Static, text.body_static),
                        (Body::Dynamic, text.body_dynamic),
                        (Body::Player, text.body_player),
                        (Body::TopDown, text.body_top_down),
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
                }
            });
            if node.kind == Kind::Empty {
                return;
            }
            group(ui, text.look, |ui| {
                if node.kind == Kind::Sprite {
                    ui.label(text.image);
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("image")
                            .selected_text(if node.image.is_empty() {
                                text.none
                            } else {
                                &node.image
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut node.image, String::new(), text.none);
                                for image in &images {
                                    ui.selectable_value(&mut node.image, image.clone(), image);
                                }
                            });
                        if system::CAN_REVEAL && ui.button(text.import_project).clicked() {
                            import_image = true;
                        }
                    });
                    ui.end_row();
                }

                if node.kind != Kind::Empty {
                    if node.kind == Kind::Text {
                        ui.label(text.kind_text);
                        ui.add(egui::TextEdit::singleline(&mut node.text).desired_width(150.0));
                        ui.end_row();
                        number(ui, text.size, &mut node.height, 1.0);
                    } else {
                        number(ui, text.width, &mut node.width, 1.0);
                        if matches!(node.kind, Kind::Rectangle | Kind::Sprite) {
                            number(ui, text.height, &mut node.height, 1.0);
                        }
                    }
                    if node.kind == Kind::Sprite {
                        ui.label(text.frames);
                        ui.add(egui::DragValue::new(&mut node.frames).range(1..=256));
                        ui.end_row();
                        if node.frames > 1 {
                            number(ui, "FPS", &mut node.fps, 0.5);
                            node.fps = node.fps.clamp(0.0, 120.0);
                        }
                    }
                    if space && matches!(node.kind, Kind::Rectangle | Kind::Sprite) {
                        number(ui, text.depth, &mut node.depth, 1.0);
                        node.depth = node.depth.clamp(1.0, 10_000.0);
                    }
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
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if import_image {
        if let Some(name) = editor.import_image() {
            if let Some(node) = editor.scene.get_mut(id) {
                node.image = name;
            }
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = import_image;
    if let Some(name) = open_script {
        editor.open_script(&name);
    }
}
