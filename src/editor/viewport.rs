//! 2D view of the scene: pan, zoom, pick and drag.

use std::path::Path;

use eframe::egui::{self, epaint::TextShape, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use super::{textures::Textures, Editor};
use crate::{
    i18n::Text,
    runtime::{Input, Runtime},
    scene::{Kind, Node, Scene, Transform},
    theme,
};

/// Size of the game screen, centered on the scene origin.
pub const SCREEN: (f32, f32) = (1280.0, 720.0);
const SNAP: f32 = 16.0;
/// Background of the game, the same in the editor, in play mode and exported.
const BACKDROP: Color32 = Color32::from_rgb(20, 22, 34);

fn snapped(value: f32) -> f32 {
    (value / SNAP).round() * SNAP
}

#[derive(Clone, Copy)]
pub(super) struct Camera {
    pub center: (f32, f32),
    pub zoom: f32,
    /// Keep the game screen fitted to the view until the user pans or zooms.
    pub fit: bool,
    dragging: Option<u64>,
    /// Dragged nodes land on multiples of [`SNAP`].
    pub snap: bool,
    /// Where the camera is gliding to.
    glide: Option<Glide>,
}

#[derive(Clone, Copy)]
enum Glide {
    Point(f32, f32),
    /// The whole screen of the game.
    Fit,
}

impl Camera {
    /// Moves smoothly to show a point of the scene.
    pub fn look_at(&mut self, x: f32, y: f32) {
        self.fit = false;
        self.glide = Some(Glide::Point(x, y));
    }

    /// Glides back to the view of the whole game screen.
    pub fn reset(&mut self) {
        self.fit = false;
        self.glide = Some(Glide::Fit);
    }

    /// Advances the glide by `dt` seconds. `fit` is the zoom that shows the screen.
    fn advance(&mut self, dt: f32, fit: f32) {
        let Some(glide) = self.glide else {
            return;
        };
        let (x, y, zoom) = match glide {
            Glide::Point(x, y) => (x, y, self.zoom),
            Glide::Fit => (0.0, 0.0, fit),
        };
        let step = 1.0 - (-14.0 * dt).exp();
        self.center.0 += (x - self.center.0) * step;
        self.center.1 += (y - self.center.1) * step;
        self.zoom += (zoom - self.zoom) * step;
        let close = (x - self.center.0).abs() < 0.5
            && (y - self.center.1).abs() < 0.5
            && (zoom - self.zoom).abs() < 0.002;
        if close {
            (self.center, self.zoom) = ((x, y), zoom);
            self.fit = matches!(glide, Glide::Fit);
            self.glide = None;
        }
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            center: (0.0, 0.0),
            zoom: 1.0,
            fit: true,
            dragging: None,
            snap: false,
            glide: None,
        }
    }
}

#[derive(Clone, Copy)]
struct View {
    origin: Pos2,
    center: (f32, f32),
    zoom: f32,
}

impl View {
    fn to_screen(self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x - self.center.0, y - self.center.1) * self.zoom
    }

    fn to_scene(self, pos: Pos2) -> (f32, f32) {
        let delta = (pos - self.origin) / self.zoom;
        (self.center.0 + delta.x, self.center.1 + delta.y)
    }
}

/// Half extents of a node in its local space.
fn half_size(node: &Node) -> (f32, f32) {
    match node.kind {
        Kind::Rectangle | Kind::Sprite => (node.width / 2.0, node.height / 2.0),
        Kind::Circle => (node.width / 2.0, node.width / 2.0),
        Kind::Text => (
            node.text.chars().count() as f32 * node.height * 0.28,
            node.height * 0.6,
        ),
        Kind::Empty => (12.0, 12.0),
    }
}

/// Topmost visible node under a point in scene space.
pub(super) fn pick(scene: &Scene, x: f32, y: f32) -> Option<u64> {
    scene
        .nodes
        .iter()
        .rev()
        .filter(|n| n.visible)
        .find(|node| {
            let (lx, ly) = scene.world(node.id).unapply(x, y);
            let (hw, hh) = half_size(node);
            match node.kind {
                Kind::Circle => lx * lx + ly * ly <= hw * hw,
                _ => lx.abs() <= hw && ly.abs() <= hh,
            }
        })
        .map(|n| n.id)
}

fn corners(view: View, world: Transform, half: (f32, f32)) -> Vec<Pos2> {
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .iter()
        .map(|(sx, sy)| {
            let (x, y) = world.apply(sx * half.0, sy * half.1);
            view.to_screen(x, y)
        })
        .collect()
}

fn draw_node(
    painter: &egui::Painter,
    view: View,
    node: &Node,
    world: Transform,
    texture: Option<&egui::TextureHandle>,
) {
    let color = Color32::from_rgb(node.color[0], node.color[1], node.color[2]);
    let center = view.to_screen(world.x, world.y);
    match node.kind {
        Kind::Rectangle => {
            let points = corners(view, world, half_size(node));
            painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
        }
        Kind::Circle => {
            painter.circle_filled(center, node.width / 2.0 * world.scale * view.zoom, color);
        }
        Kind::Text => {
            let size = (node.height * world.scale * view.zoom).clamp(1.0, 400.0);
            let galley =
                painter.layout_no_wrap(node.text.clone(), egui::FontId::proportional(size), color);
            let angle = world.rotation.to_radians();
            let offset = egui::emath::Rot2::from_angle(angle) * (galley.size() / 2.0);
            painter.add(TextShape::new(center - offset, galley, color).with_angle(angle));
        }
        Kind::Sprite => {
            let points = corners(view, world, half_size(node));
            match texture {
                Some(texture) => {
                    let mut mesh = egui::Mesh::with_texture(texture.id());
                    let uvs = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
                    for (pos, (u, v)) in points.into_iter().zip(uvs) {
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos,
                            uv: Pos2::new(u, v),
                            color: Color32::WHITE,
                        });
                    }
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(0, 2, 3);
                    painter.add(Shape::mesh(mesh));
                }
                // No image yet: show where the sprite is.
                None => {
                    painter.add(Shape::closed_line(points, Stroke::new(2.0, color)));
                }
            }
        }
        Kind::Empty => {}
    }
}

/// Game screen with keyboard and on-screen controls.
pub(super) fn play(
    runtime: &mut Runtime,
    textures: &mut Textures,
    dir: &Path,
    ui: &mut egui::Ui,
    text: &Text,
) {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());

    // Buttons that stay pressed while held, for touch screens.
    let size = Vec2::new(72.0, 56.0);
    let bottom = rect.bottom() - size.y - 16.0;
    let (left, right) = (rect.left() + 16.0, rect.right() - 16.0 - size.x);
    let middle = left + size.x + 8.0;
    // Label, position and what it presses. Top-down games get a cross of
    // arrows and the action button.
    // Nothing jumps there: it is a plain action button for scripts.
    let action = if runtime.top_down() { "A" } else { text.jump };
    let mut places = vec![(action, Pos2::new(right, bottom), 2)];
    if runtime.top_down() {
        let row = bottom - size.y - 8.0;
        places.extend([
            ("<", Pos2::new(left, row), 0),
            (">", Pos2::new(middle + size.x + 8.0, row), 1),
            ("^", Pos2::new(middle, row - size.y - 8.0), 3),
            ("v", Pos2::new(middle, bottom), 4),
        ]);
    } else {
        places.extend([
            ("<", Pos2::new(left, bottom), 0),
            (">", Pos2::new(middle, bottom), 1),
        ]);
    }
    let buttons: Vec<Rect> = places
        .iter()
        .map(|&(_, at, _)| Rect::from_min_size(at, size))
        .collect();
    let held = ui.input(|i| {
        let mut pressed: Vec<Pos2> = i
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Touch { pos, phase, .. } if *phase != egui::TouchPhase::End => {
                    Some(*pos)
                }
                _ => None,
            })
            .collect();
        if i.pointer.primary_down() {
            pressed.extend(i.pointer.interact_pos());
        }
        buttons
            .iter()
            .map(|button| pressed.iter().any(|p| button.contains(*p)))
            .collect::<Vec<bool>>()
    });
    let holds = |action| places.iter().zip(&held).any(|(p, h)| p.2 == action && *h);

    let input = ui.input(|i| {
        use egui::Key;
        let down = |keys: &[Key]| keys.iter().any(|k| i.key_down(*k));
        Input {
            left: holds(0) || down(&[Key::ArrowLeft, Key::A]),
            right: holds(1) || down(&[Key::ArrowRight, Key::D]),
            up: holds(3) || down(&[Key::ArrowUp, Key::W]),
            down: holds(4) || down(&[Key::ArrowDown, Key::S]),
            jump: holds(2) || down(&[Key::Space, Key::ArrowUp, Key::W]),
        }
    });

    runtime.update(ui.input(|i| i.stable_dt), input);
    ui.ctx().request_repaint();

    let view = View {
        origin: rect.center(),
        center: runtime.camera(),
        zoom: (rect.width() / SCREEN.0).min(rect.height() / SCREEN.1),
    };
    let screen = Rect::from_center_size(rect.center(), Vec2::from(SCREEN) * view.zoom);
    ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
    let painter = ui.painter().with_clip_rect(screen.intersect(rect));
    painter.rect_filled(screen, 0.0, BACKDROP);
    for node in runtime.scene.nodes.iter().filter(|n| n.visible) {
        let texture = textures.get(painter.ctx(), dir, &node.image);
        let world = runtime.scene.world(node.id);
        draw_node(&painter, view, node, world, texture.as_ref());
    }

    for ((button, (label, ..)), held) in buttons.iter().zip(&places).zip(&held) {
        let alpha = if *held { 90 } else { 35 };
        ui.painter()
            .rect_filled(*button, 10.0, Color32::from_white_alpha(alpha));
        ui.painter().text(
            button.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(18.0),
            Color32::WHITE,
        );
    }
}

pub(super) fn show(editor: &mut Editor, ui: &mut egui::Ui) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = response.rect;
    let camera = &mut editor.camera;
    let fit = (rect.width() / SCREEN.0)
        .min(rect.height() / SCREEN.1)
        .min(1.0)
        * 0.92;
    if camera.fit && rect.width() > 50.0 && rect.height() > 50.0 {
        camera.zoom = fit;
    }
    // Panning or zooming by hand takes over from a glide.
    if response.dragged() {
        camera.glide = None;
    }
    camera.advance(ui.input(|i| i.stable_dt).min(0.05), fit);
    if camera.glide.is_some() {
        ui.ctx().request_repaint();
    }
    let mut view = View {
        origin: rect.center(),
        center: camera.center,
        zoom: camera.zoom,
    };

    // Wheel or pinch zooms around the pointer.
    if let Some(pointer) = response.hover_pos() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        let factor = pinch * (scroll * 0.002).exp();
        if factor != 1.0 {
            camera.glide = None;
            let before = view.to_scene(pointer);
            camera.fit = false;
            view.zoom = (view.zoom * factor).clamp(0.05, 20.0);
            let after = view.to_scene(pointer);
            view.center.0 += before.0 - after.0;
            view.center.1 += before.1 - after.1;
        }
    }

    let primary = egui::PointerButton::Primary;
    if response.drag_started_by(primary) {
        let start = ui
            .input(|i| i.pointer.press_origin())
            .map(|p| view.to_scene(p));
        camera.dragging = start.and_then(|(x, y)| pick(&editor.scene, x, y));
        if camera.dragging.is_some() {
            editor.selected = camera.dragging;
        }
    }
    if response.dragged() {
        let delta = response.drag_delta() / view.zoom;
        match camera.dragging.filter(|_| response.dragged_by(primary)) {
            Some(id) => {
                let parent = editor.scene.get(id).and_then(|n| n.parent);
                let base = parent.map_or(Transform::IDENTITY, |p| editor.scene.world(p));
                // The delta expressed in the parent's space.
                let local = base.unapply(base.x + delta.x, base.y + delta.y);
                if let Some(node) = editor.scene.get_mut(id) {
                    node.x += local.0;
                    node.y += local.1;
                }
            }
            None => {
                camera.fit = false;
                view.center.0 -= delta.x;
                view.center.1 -= delta.y;
            }
        }
    }
    if response.drag_stopped() {
        // Whole pixels are easier to read in the inspector.
        if let Some(node) = camera
            .dragging
            .take()
            .and_then(|id| editor.scene.get_mut(id))
        {
            if camera.snap {
                (node.x, node.y) = (snapped(node.x), snapped(node.y));
            } else {
                (node.x, node.y) = (node.x.round(), node.y.round());
            }
        }
    }
    if response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let (x, y) = view.to_scene(pointer);
            editor.selected = pick(&editor.scene, x, y);
        }
    }
    camera.center = view.center;
    camera.zoom = view.zoom;

    let painter = painter.with_clip_rect(rect);
    painter.rect_filled(rect, 6.0, BACKDROP);
    grid(&painter, rect, view, Color32::from_rgb(150, 153, 168));

    let screen = Rect::from_min_max(
        view.to_screen(-SCREEN.0 / 2.0, -SCREEN.1 / 2.0),
        view.to_screen(SCREEN.0 / 2.0, SCREEN.1 / 2.0),
    );
    painter.rect_stroke(
        screen,
        0.0,
        Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.5)),
        egui::StrokeKind::Middle,
    );

    for node in editor.scene.nodes.iter().filter(|n| n.visible) {
        let texture = editor.textures.get(painter.ctx(), &editor.dir, &node.image);
        let world = editor.scene.world(node.id);
        draw_node(&painter, view, node, world, texture.as_ref());
    }
    if let Some(node) = editor.selected.and_then(|id| editor.scene.get(id)) {
        let world = editor.scene.world(node.id);
        let outline = corners(view, world, half_size(node));
        painter.add(Shape::closed_line(outline, Stroke::new(2.0, theme::ACCENT)));
        painter.circle_filled(view.to_screen(world.x, world.y), 4.0, Color32::WHITE);
    }
}

fn grid(painter: &egui::Painter, rect: Rect, view: View, color: Color32) {
    let mut step = 64.0;
    while step * view.zoom < 24.0 {
        step *= 2.0;
    }
    let stroke = Stroke::new(1.0, color.gamma_multiply(0.18));
    let (left, top) = view.to_scene(rect.min);
    let (right, bottom) = view.to_scene(rect.max);
    let mut x = (left / step).floor() * step;
    while x <= right {
        painter.vline(view.to_screen(x, 0.0).x, rect.y_range(), stroke);
        x += step;
    }
    let mut y = (top / step).floor() * step;
    while y <= bottom {
        painter.hline(rect.x_range(), view.to_screen(0.0, y).y, stroke);
        y += step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reset_glides_until_the_screen_fits() {
        let mut camera = Camera::default();
        camera.look_at(100.0, 0.0);
        camera.advance(0.016, 0.5);
        assert!(camera.center.0 > 0.0 && camera.center.0 < 100.0);
        camera.reset();
        for _ in 0..200 {
            camera.advance(0.016, 0.5);
        }
        assert!(camera.fit && camera.center == (0.0, 0.0) && camera.zoom == 0.5);
    }

    #[test]
    fn snaps_to_the_grid() {
        assert_eq!(snapped(23.0), 16.0);
        assert_eq!(snapped(-25.0), -32.0);
    }

    #[test]
    fn picks_the_topmost_visible_node() {
        let mut scene = Scene::default();
        let below = scene.add(Node::default());
        let above = scene.add(Node {
            kind: Kind::Circle,
            width: 40.0,
            ..Default::default()
        });
        assert_eq!(pick(&scene, 0.0, 0.0), Some(above));
        assert_eq!(pick(&scene, 45.0, 45.0), Some(below));
        assert_eq!(pick(&scene, 500.0, 0.0), None);
        scene.get_mut(above).unwrap().visible = false;
        assert_eq!(pick(&scene, 0.0, 0.0), Some(below));
    }
}
