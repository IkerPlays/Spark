//! 2D view of the scene: pan, zoom, pick and drag.

use std::path::Path;

use std::collections::HashMap;

use eframe::egui::{self, epaint::TextShape, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use super::{textures::Textures, Editor};
use crate::{
    i18n::Text,
    particles,
    runtime::{Input, Runtime},
    scene::{Kind, Node, Scene, Transform},
    theme,
};

/// Size of the game screen, centered on the scene origin.
pub const SCREEN: (f32, f32) = (1280.0, 720.0);
pub(super) const SNAP: f32 = 16.0;
/// Background of the game, the same in the editor, in play mode and exported.
pub(super) const BACKDROP: Color32 = Color32::from_rgb(20, 22, 34);

fn snapped(value: f32) -> f32 {
    (value / SNAP).round() * SNAP
}

#[derive(Clone, Copy)]
pub(super) struct Camera {
    pub center: (f32, f32),
    pub zoom: f32,
    /// Keep the game screen fitted to the view until the user pans or zooms.
    pub fit: bool,
    dragging: Option<(u64, Grip)>,
    /// Dragged nodes land on multiples of [`SNAP`].
    pub snap: bool,
    /// Where the camera is gliding to.
    glide: Option<Glide>,
}

/// What a drag does to the node it started on.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Grip {
    Move,
    Resize,
    Rotate,
}

/// How close a press has to be to a handle, in points. Wide enough for fingers.
const REACH: f32 = 16.0;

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
        Kind::Rectangle
        | Kind::Sprite
        | Kind::Cylinder
        | Kind::Cone
        | Kind::Torus
        | Kind::Model => (node.width / 2.0, node.height / 2.0),
        Kind::Circle => (node.width / 2.0, node.width / 2.0),
        Kind::Text => (
            node.text.chars().count() as f32 * node.height * 0.28,
            node.height * 0.6,
        ),
        Kind::Empty | Kind::Light | Kind::Camera | Kind::Instance | Kind::Particles => (12.0, 12.0),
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

/// Where the handle that turns a node is: above the middle of its top side.
fn rotate_handle(view: View, world: Transform, half: (f32, f32)) -> Pos2 {
    let (x, y) = world.apply(0.0, -half.1);
    let top = view.to_screen(x, y);
    let (sin, cos) = world.rotation.to_radians().sin_cos();
    top + Vec2::new(sin, -cos) * 28.0
}

/// Text takes its size from what it says, so it has no corners to drag.
fn resizable(kind: Kind) -> bool {
    matches!(kind, Kind::Rectangle | Kind::Circle | Kind::Sprite)
}

/// The handle of the selected node under `pointer`.
fn handle_at(view: View, world: Transform, node: &Node, pointer: Pos2) -> Option<Grip> {
    let half = half_size(node);
    if rotate_handle(view, world, half).distance(pointer) <= REACH {
        return Some(Grip::Rotate);
    }
    let near = |corner: &Pos2| corner.distance(pointer) <= REACH;
    (resizable(node.kind) && corners(view, world, half).iter().any(near)).then_some(Grip::Resize)
}

/// Gives a node the size that puts one of its corners at a point of the scene.
/// It stays centered where it is.
fn resize(node: &mut Node, world: Transform, point: (f32, f32), snap: bool) {
    let (x, y) = world.unapply(point.0, point.1);
    let size = |half: f32| {
        let full = half.abs() * 2.0;
        if snap {
            snapped(full).max(SNAP)
        } else {
            full.round().max(4.0)
        }
    };
    if node.kind == Kind::Circle {
        node.width = size(x.abs().max(y.abs()));
    } else {
        node.width = size(x);
        node.height = size(y);
    }
}

/// The rotation that points the top of a node at `point`, between -180 and 180.
fn angle_towards(world: Transform, parent_rotation: f32, point: (f32, f32), snap: bool) -> f32 {
    let angle = (point.1 - world.y).atan2(point.0 - world.x).to_degrees() + 90.0;
    let step = if snap { 15.0 } else { 1.0 };
    let turned = ((angle - parent_rotation) / step).round() * step;
    (turned + 180.0).rem_euclid(360.0) - 180.0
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
    time: f32,
) {
    let color = Color32::from_rgb(node.color[0], node.color[1], node.color[2]);
    let center = view.to_screen(world.x, world.y);
    match node.kind {
        // Shapes of 3D scenes are flat here.
        Kind::Rectangle | Kind::Cylinder | Kind::Cone | Kind::Torus | Kind::Model => {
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
                    let (frame, frames) = node.frame(time);
                    let (from, to) = (
                        frame as f32 / frames as f32,
                        (frame + 1) as f32 / frames as f32,
                    );
                    let uvs = [(from, 0.0), (to, 0.0), (to, 1.0), (from, 1.0)];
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
        Kind::Empty | Kind::Light | Kind::Camera | Kind::Instance => {}
        Kind::Particles => {
            for particle in particles::at(node, time) {
                let [x, y, _] = particle.offset;
                let at = view.to_screen(world.x + x * world.scale, world.y + y * world.scale);
                let radius = node.width / 2.0 * particle.size * world.scale * view.zoom;
                painter.circle_filled(at, radius, color);
            }
        }
    }
}

/// The buttons that stay pressed while held, for touch screens.
pub(super) struct Pad<'a> {
    /// Label, area, what it presses and whether it is held: 0 left, 1 right,
    /// 2 action, 3 up and 4 down.
    buttons: Vec<(&'a str, Rect, u8, bool)>,
}

impl<'a> Pad<'a> {
    /// `cross` adds up and down to the left and right arrows.
    pub fn read(ui: &egui::Ui, rect: Rect, cross: bool, action: &'a str) -> Self {
        let size = Vec2::new(72.0, 56.0);
        let bottom = rect.bottom() - size.y - 16.0;
        let (left, right) = (rect.left() + 16.0, rect.right() - 16.0 - size.x);
        let middle = left + size.x + 8.0;
        let mut places = vec![(action, Pos2::new(right, bottom), 2)];
        if cross {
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
        let pressed = ui.input(|i| {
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
            pressed
        });
        let buttons = places
            .into_iter()
            .map(|(label, at, action)| {
                let area = Rect::from_min_size(at, size);
                let held = pressed.iter().any(|p| area.contains(*p));
                (label, area, action, held)
            })
            .collect();
        Self { buttons }
    }

    pub fn holds(&self, action: u8) -> bool {
        self.buttons.iter().any(|b| b.2 == action && b.3)
    }

    pub fn paint(&self, painter: &egui::Painter) {
        for &(label, area, _, held) in &self.buttons {
            let alpha = if held { 90 } else { 35 };
            painter.rect_filled(area, 10.0, Color32::from_white_alpha(alpha));
            painter.text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(18.0),
                Color32::WHITE,
            );
        }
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

    // Nothing jumps seen from above: it is a plain action button for scripts.
    let action = if runtime.top_down() { "A" } else { text.jump };
    let pad = Pad::read(ui, rect, runtime.top_down(), action);
    let input = ui.input(|i| {
        use egui::Key;
        let down = |keys: &[Key]| keys.iter().any(|k| i.key_down(*k));
        Input {
            left: pad.holds(0) || down(&[Key::ArrowLeft, Key::A]),
            right: pad.holds(1) || down(&[Key::ArrowRight, Key::D]),
            up: pad.holds(3) || down(&[Key::ArrowUp, Key::W]),
            down: pad.holds(4) || down(&[Key::ArrowDown, Key::S]),
            jump: pad.holds(2) || down(&[Key::Space, Key::ArrowUp, Key::W]),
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
    for node in runtime.scene.nodes.iter().filter(|n| n.visible && !n.hud) {
        let texture = textures.get(painter.ctx(), dir, &node.image);
        let world = runtime.scene.world(node.id);
        draw_node(
            &painter,
            view,
            node,
            world,
            texture.as_ref(),
            runtime.time(),
        );
    }
    overlay(
        &painter,
        rect,
        &runtime.scene,
        textures,
        dir,
        runtime.time(),
    );
    pad.paint(ui.painter());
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
    let time = ui.input(|i| i.time) as f32;
    let (shown, owners) = editor.shown(time);
    let camera = &mut editor.camera;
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
        camera.dragging = ui.input(|i| i.pointer.press_origin()).and_then(|press| {
            // The handles of the selection win over the nodes below them.
            let handle = editor
                .selected
                .and_then(|id| editor.scene.get(id))
                .and_then(|node| {
                    let world = editor.scene.world(node.id);
                    handle_at(view, world, node, press).map(|grip| (node.id, grip))
                });
            handle.or_else(|| {
                let (x, y) = view.to_scene(press);
                pick_owner(&shown, &owners, x, y).map(|id| (id, Grip::Move))
            })
        });
        if let Some((id, _)) = camera.dragging {
            editor.selected = Some(id);
        }
    }
    if response.dragged() {
        let delta = response.drag_delta() / view.zoom;
        let pointer = response.interact_pointer_pos().map(|p| view.to_scene(p));
        match camera.dragging.filter(|_| response.dragged_by(primary)) {
            Some((id, grip)) => {
                let parent = editor.scene.get(id).and_then(|n| n.parent);
                let base = parent.map_or(Transform::IDENTITY, |p| editor.scene.world(p));
                let world = editor.scene.world(id);
                // The delta expressed in the parent's space.
                let local = base.unapply(base.x + delta.x, base.y + delta.y);
                if let Some(node) = editor.scene.get_mut(id) {
                    match (grip, pointer) {
                        (Grip::Move, _) => {
                            node.x += local.0;
                            node.y += local.1;
                        }
                        (Grip::Resize, Some(point)) => resize(node, world, point, camera.snap),
                        (Grip::Rotate, Some(point)) => {
                            node.rotation = angle_towards(world, base.rotation, point, camera.snap);
                        }
                        (_, None) => {}
                    }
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
        let moved = camera.dragging.take().filter(|d| d.1 == Grip::Move);
        if let Some(node) = moved.and_then(|(id, _)| editor.scene.get_mut(id)) {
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
            editor.selected = pick_owner(&shown, &owners, x, y);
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

    for node in shown.nodes.iter().filter(|n| n.visible) {
        let texture = editor.textures.get(painter.ctx(), &editor.dir, &node.image);
        let world = shown.world(node.id);
        draw_node(&painter, view, node, world, texture.as_ref(), time);
    }
    // Keep moving what moves.
    if editor.preview || shown.nodes.iter().any(|n| n.kind == Kind::Particles) {
        ui.ctx().request_repaint();
    }
    // A marker where an instance or an emitter is, since they have no shape.
    for node in &editor.scene.nodes {
        if matches!(node.kind, Kind::Instance | Kind::Particles) && node.visible {
            let world = editor.scene.world(node.id);
            let at = view.to_screen(world.x, world.y);
            painter.circle_stroke(at, 6.0, Stroke::new(1.5, theme::ACCENT));
        }
    }
    if let Some(node) = editor.selected.and_then(|id| editor.scene.get(id)) {
        let world = editor.scene.world(node.id);
        let half = half_size(node);
        let outline = corners(view, world, half);
        if resizable(node.kind) {
            for corner in &outline {
                let handle = Rect::from_center_size(*corner, Vec2::splat(9.0));
                painter.rect_filled(handle, 2.0, theme::ACCENT);
            }
        }
        let turn = rotate_handle(view, world, half);
        let (x, y) = world.apply(0.0, -half.1);
        painter.line_segment(
            [view.to_screen(x, y), turn],
            Stroke::new(1.5, theme::ACCENT),
        );
        painter.circle_filled(turn, 6.0, theme::ACCENT);
        painter.add(Shape::closed_line(outline, Stroke::new(2.0, theme::ACCENT)));
        painter.circle_filled(view.to_screen(world.x, world.y), 4.0, Color32::WHITE);
    }
}

/// The node of the edited scene under a point: a node brought by an instance
/// stands for the instance.
fn pick_owner(shown: &Scene, owners: &HashMap<u64, u64>, x: f32, y: f32) -> Option<u64> {
    pick(shown, x, y).map(|id| owners.get(&id).copied().unwrap_or(id))
}

/// Draws the nodes that stay on the screen, such as scores: their position is
/// counted from its centre, whatever the camera does.
pub(super) fn overlay(
    painter: &egui::Painter,
    rect: Rect,
    scene: &Scene,
    textures: &mut Textures,
    dir: &Path,
    time: f32,
) {
    let view = View {
        origin: rect.center(),
        center: (0.0, 0.0),
        zoom: (rect.width() / SCREEN.0).min(rect.height() / SCREEN.1),
    };
    for node in scene.nodes.iter().filter(|n| n.visible && n.hud) {
        let texture = textures.get(painter.ctx(), dir, &node.image);
        draw_node(
            painter,
            view,
            node,
            scene.world(node.id),
            texture.as_ref(),
            time,
        );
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
    fn handles_resize_and_turn_a_node() {
        let view = View {
            origin: Pos2::ZERO,
            center: (0.0, 0.0),
            zoom: 1.0,
        };
        let mut node = Node {
            width: 100.0,
            height: 60.0,
            ..Default::default()
        };
        let world = Transform::IDENTITY;
        let corner = handle_at(view, world, &node, Pos2::new(52.0, 31.0));
        assert_eq!(corner, Some(Grip::Resize));
        let above = handle_at(view, world, &node, Pos2::new(0.0, -58.0));
        assert_eq!(above, Some(Grip::Rotate));
        assert_eq!(handle_at(view, world, &node, Pos2::ZERO), None);

        resize(&mut node, world, (80.0, -20.0), false);
        assert_eq!((node.width, node.height), (160.0, 40.0));
        resize(&mut node, world, (1.0, 1.0), true);
        assert_eq!((node.width, node.height), (SNAP, SNAP));

        assert_eq!(angle_towards(world, 0.0, (10.0, 0.0), false), 90.0);
        assert_eq!(angle_towards(world, 90.0, (10.0, 0.0), false), 0.0);
        assert_eq!(angle_towards(world, 0.0, (-10.0, -1.0), true), -90.0);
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
