use eframe::egui::{self, DragValue};

use super::Editor;
use crate::{
    i18n::Text,
    scene::{Body, Kind, Node},
    script::EXTENSION,
    theme,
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

fn slider(ui: &mut egui::Ui, label: &str, value: &mut f32, to: f32) {
    ui.label(label);
    ui.add(egui::Slider::new(value, 0.0..=to).max_decimals(2));
    ui.end_row();
}

fn color(ui: &mut egui::Ui, label: &str, value: &mut [u8; 3]) {
    ui.label(label);
    ui.color_edit_button_srgb(value);
    ui.end_row();
}

/// Keyframes: moments where the node is somewhere else.
fn animation(
    ui: &mut egui::Ui,
    text: &Text,
    node: &mut Node,
    preview: &mut bool,
    key_time: &mut f32,
) {
    theme::card(ui).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::CollapsingHeader::new(text.animation)
            .id_salt("animation")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(DragValue::new(key_time).speed(0.05).range(0.0..=600.0));
                    if ui.button(text.add_key).clicked() {
                        node.add_key(*key_time);
                        *key_time += 0.5;
                    }
                });
                let mut remove = None;
                for (index, key) in node.keys.clone().iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button(format!("{:.2} s", key.time)).clicked() {
                            (node.x, node.y, node.z) = (key.x, key.y, key.z);
                            (node.rotation, node.scale) = (key.rotation, key.scale);
                            *key_time = key.time;
                        }
                        if ui.small_button("x").on_hover_text(text.delete).clicked() {
                            remove = Some(index);
                        }
                    });
                }
                if let Some(index) = remove {
                    node.keys.remove(index);
                }
                ui.checkbox(&mut node.repeat, text.repeat);
                ui.checkbox(preview, text.preview);
            });
    });
}

/// Sun, sky and air of a 3D scene, shown while nothing is selected.
fn world(editor: &mut Editor, ui: &mut egui::Ui, text: &Text) {
    let environment = &mut editor.scene.environment;
    egui::ScrollArea::vertical()
        .id_salt("world")
        .auto_shrink(false)
        .show(ui, |ui| {
            group(ui, text.sun, |ui| {
                number(ui, text.sun_angle, &mut environment.sun_angle, 1.0);
                number(ui, text.sun_height, &mut environment.sun_height, 0.5);
                environment.sun_height = environment.sun_height.clamp(5.0, 90.0);
                color(ui, text.color, &mut environment.sun_color);
                slider(ui, text.energy, &mut environment.sun_energy, 3.0);
            });
            group(ui, text.world, |ui| {
                color(ui, text.sky, &mut environment.sky);
                color(ui, text.horizon, &mut environment.horizon);
                color(ui, text.ground_color, &mut environment.ground);
                slider(ui, text.ambient, &mut environment.ambient, 3.0);
                slider(ui, text.fog, &mut environment.fog, 5.0);
                slider(ui, text.glow, &mut environment.glow, 3.0);
            });
            if ui.button(text.reset).clicked() {
                *environment = Default::default();
            }
        });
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
        if editor.is_3d() {
            world(editor, ui, text);
        }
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
    let mut model = None;
    let models = editor.models();
    let file = editor.scene.get(id).map(|n| n.model.clone());
    let clips = editor.clips_of(&file.unwrap_or_default());
    let space = editor.is_3d();
    let images = editor.images();
    // An instance cannot hold the scene it is in.
    let others: Vec<String> = editor
        .scenes()
        .into_iter()
        .filter(|name| *name != editor.scene_name)
        .collect();
    let (preview, key_time) = (&mut editor.preview, &mut editor.key_time);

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

                if !node.kind.is_helper() {
                    ui.label(text.on_screen);
                    ui.checkbox(&mut node.hud, "");
                    ui.end_row();
                }
            });
            group(ui, text.transform, |ui| {
                number(ui, "X", &mut node.x, 1.0);
                number(ui, "Y", &mut node.y, 1.0);
                if space {
                    number(ui, "Z", &mut node.z, 1.0);
                }
                number(ui, text.rotation, &mut node.rotation, 1.0);
                if node.kind == Kind::Camera {
                    number(ui, text.look_down, &mut node.pitch, 1.0);
                    node.pitch = node.pitch.clamp(-89.0, 89.0);
                }
                number(ui, text.scale, &mut node.scale, 0.01);
                node.scale = node.scale.max(0.01);
            });
            animation(ui, text, node, preview, key_time);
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

                if !node.kind.is_helper() {
                    let bodies = [
                        (Body::None, text.none),
                        (Body::Static, text.body_static),
                        (Body::Dynamic, text.body_dynamic),
                        (Body::Player, text.body_player),
                        (Body::TopDown, text.body_top_down),
                        (Body::Rigid, text.body_rigid),
                        (Body::Area, text.body_area),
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
                    if node.body == Body::Rigid {
                        slider(ui, text.bounce, &mut node.bounce, 1.0);
                    }
                }
            });
            match node.kind {
                Kind::Empty => return,
                Kind::Instance => {
                    group(ui, text.kind_instance, |ui| {
                        ui.label(text.scene);
                        egui::ComboBox::from_id_salt("instance")
                            .selected_text(if node.instance.is_empty() {
                                text.none
                            } else {
                                &node.instance
                            })
                            .show_ui(ui, |ui| {
                                for name in &others {
                                    ui.selectable_value(&mut node.instance, name.clone(), name);
                                }
                            });
                        ui.end_row();
                    });
                    return;
                }
                Kind::Particles => {
                    group(ui, text.kind_particles, |ui| {
                        color(ui, text.color, &mut node.color);
                        number(ui, text.size, &mut node.width, 0.5);
                        node.width = node.width.clamp(1.0, 200.0);
                        ui.label(text.amount);
                        ui.add(DragValue::new(&mut node.amount).range(1..=crate::particles::MOST));
                        ui.end_row();
                        number(ui, text.lifetime, &mut node.lifetime, 0.05);
                        node.lifetime = node.lifetime.clamp(0.1, 30.0);
                        number(ui, text.speed, &mut node.speed, 2.0);
                        number(ui, text.spread, &mut node.spread, 1.0);
                        node.spread = node.spread.clamp(0.0, 180.0);
                        number(ui, text.gravity, &mut node.gravity, 5.0);
                    });
                    return;
                }
                Kind::Light => {
                    group(ui, text.kind_light, |ui| {
                        color(ui, text.color, &mut node.color);
                        slider(ui, text.energy, &mut node.energy, 5.0);
                        number(ui, text.range, &mut node.range, 5.0);
                        node.range = node.range.clamp(10.0, 10_000.0);
                    });
                    return;
                }
                Kind::Camera => {
                    group(ui, text.kind_camera, |ui| {
                        number(ui, text.field_of_view, &mut node.fov, 0.5);
                        node.fov = node.fov.clamp(20.0, 120.0);
                    });
                    return;
                }
                _ => {}
            }
            group(ui, text.look, |ui| {
                if node.kind == Kind::Model {
                    ui.label(text.kind_model);
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("model")
                            .selected_text(if node.model.is_empty() {
                                text.none
                            } else {
                                &node.model
                            })
                            .show_ui(ui, |ui| {
                                for name in &models {
                                    let chosen = node.model == *name;
                                    if ui.selectable_label(chosen, name).clicked() {
                                        model = Some(name.clone());
                                    }
                                }
                            });
                        if ui.button(text.import_project).clicked() {
                            import_image = true;
                        }
                    });
                    ui.end_row();
                }

                if node.kind == Kind::Model && !clips.is_empty() {
                    ui.label(text.animation);
                    egui::ComboBox::from_id_salt("clip")
                        .selected_text(if node.clip.is_empty() {
                            text.none
                        } else {
                            &node.clip
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut node.clip, String::new(), text.none);
                            for clip in &clips {
                                ui.selectable_value(&mut node.clip, clip.clone(), clip);
                            }
                        });
                    ui.end_row();
                }

                // In 3D any shape can be covered with a picture.
                if node.kind == Kind::Sprite
                    || (space && node.kind.is_shape() && node.kind != Kind::Model)
                {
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
                        if ui.button(text.import_project).clicked() {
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
                        if node.kind != Kind::Circle {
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
                    if space && node.kind.is_shape() && node.kind != Kind::Circle {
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
            // Models bring their own materials.
            if space && node.kind.is_shape() {
                group(ui, text.material, |ui| {
                    if node.kind != Kind::Model {
                        slider(ui, text.metallic, &mut node.metallic, 1.0);
                        slider(ui, text.roughness, &mut node.roughness, 1.0);
                    }
                    slider(ui, text.emission, &mut node.emission, 3.0);
                });
            }
        });

    if parent != current {
        editor.scene.reparent(id, parent);
    }
    if let Some(name) = model {
        editor.use_model(id, name, text);
    }
    if import_image {
        editor.import(Some(id));
    }
    if let Some(name) = open_script {
        editor.open_script(&name);
    }
}
