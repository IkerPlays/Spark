//! The 3D views of the editor and of the game: camera, picking and controls.

use std::path::Path;

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke};

use super::{
    textures,
    viewport::{Pad, SNAP},
    Editor,
};
use crate::{
    i18n::Text,
    render3d::{self, Form, Frame, Object, Picture},
    runtime::{Input, Runtime},
    scene::{Kind, Scene},
    theme,
};

/// Scene points are x to the right, y down and z away from the viewer.
type Point = [f32; 3];

const NEAR: f32 = 10.0;

/// A camera that circles around a point.
#[derive(Clone, Copy)]
pub(super) struct Orbit {
    /// Radians around the vertical axis.
    yaw: f32,
    /// Radians looking down.
    pitch: f32,
    distance: f32,
    pub target: Point,
    /// The node a drag is moving, if it did not start on empty space.
    moving: Option<u64>,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: 0.5,
            pitch: 0.5,
            distance: 900.0,
            target: [0.0; 3],
            moving: None,
        }
    }
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The camera of one frame: where it is, its axes and where it draws.
#[derive(Clone, Copy)]
struct Lens {
    eye: Point,
    right: Point,
    up: Point,
    forward: Point,
    rect: Rect,
    focal: f32,
}

impl Lens {
    fn new(orbit: &Orbit, rect: Rect) -> Self {
        let (sin_yaw, cos_yaw) = orbit.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = orbit.pitch.sin_cos();
        // y grows downwards, so looking down is a positive y.
        let forward = [sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch];
        let right = [cos_yaw, 0.0, -sin_yaw];
        let up = [sin_yaw * sin_pitch, -cos_pitch, cos_yaw * sin_pitch];
        let target = orbit.target;
        Self {
            eye: [
                target[0] - forward[0] * orbit.distance,
                target[1] - forward[1] * orbit.distance,
                target[2] - forward[2] * orbit.distance,
            ],
            right,
            up,
            forward,
            rect,
            focal: rect.height() * render3d::FOCAL,
        }
    }

    /// Screen position and depth of a point in front of the camera.
    fn project(&self, point: Point) -> Option<(Pos2, f32)> {
        let from = sub(point, self.eye);
        let depth = dot(from, self.forward);
        (depth > NEAR).then(|| {
            let scale = self.focal / depth;
            let offset = egui::vec2(dot(from, self.right), -dot(from, self.up)) * scale;
            (self.rect.center() + offset, depth)
        })
    }

    /// The direction of the line of sight through a screen point.
    fn ray(&self, screen: Pos2) -> Point {
        let offset = (screen - self.rect.center()) / self.focal;
        std::array::from_fn(|i| self.forward[i] + self.right[i] * offset.x - self.up[i] * offset.y)
    }

    /// Where the line of sight through a screen point crosses the height `y`.
    fn on_height(&self, screen: Pos2, y: f32) -> Option<Point> {
        let ray = self.ray(screen);
        let distance = (y - self.eye[1]) / ray[1];
        (distance.is_finite() && distance > 0.0)
            .then(|| std::array::from_fn(|i| self.eye[i] + ray[i] * distance))
    }
}

/// A node placed in space.
#[derive(Clone, Copy)]
struct Solid {
    center: Point,
    /// Half of the width, height and depth.
    half: Point,
    yaw: f32,
}

impl Solid {
    fn point(&self, local: Point) -> Point {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        [
            self.center[0] + local[0] * cos - local[2] * sin,
            self.center[1] + local[1],
            self.center[2] + local[0] * sin + local[2] * cos,
        ]
    }

    /// The corners of the box around it, and the edges joining them.
    fn outline(&self) -> [(Point, Point); 12] {
        let corner = |i: usize| {
            self.point(std::array::from_fn(|axis| {
                if i >> axis & 1 == 1 {
                    self.half[axis]
                } else {
                    -self.half[axis]
                }
            }))
        };
        let mut edges = [(0, 0); 12];
        let mut next = 0;
        for a in 0..8 {
            for bit in [1, 2, 4] {
                if a & bit == 0 {
                    edges[next] = (a, a | bit);
                    next += 1;
                }
            }
        }
        edges.map(|(a, b)| (corner(a), corner(b)))
    }
}

fn solid(scene: &Scene, id: u64) -> Option<Solid> {
    let node = scene.get(id)?;
    let (center, yaw, scale) = scene.world3(id);
    let (width, height, depth) = match node.kind {
        Kind::Circle => (node.width, node.width, node.width),
        Kind::Empty | Kind::Text => (24.0, 24.0, 24.0),
        Kind::Rectangle | Kind::Sprite => (node.width, node.height, node.depth),
    };
    Some(Solid {
        center,
        half: [width, height, depth].map(|side| side * scale / 2.0),
        yaw,
    })
}

/// Where a line of sight meets a node, as the distance along it.
fn hit(solid: &Solid, sphere: bool, eye: Point, ray: Point) -> Option<f32> {
    // The line seen from the node, so that its box is not turned.
    let (sin, cos) = solid.yaw.to_radians().sin_cos();
    let turn = |v: Point| [v[0] * cos + v[2] * sin, v[1], v[2] * cos - v[0] * sin];
    let (from, ray) = (turn(sub(eye, solid.center)), turn(ray));
    if sphere {
        let radius = solid.half[0];
        let (a, b) = (dot(ray, ray), dot(from, ray));
        let discriminant = b * b - a * (dot(from, from) - radius * radius);
        return (discriminant >= 0.0)
            .then(|| (-b - discriminant.sqrt()) / a)
            .filter(|t| *t > 0.0);
    }
    let (mut enter, mut leave) = (0.0_f32, f32::INFINITY);
    for axis in 0..3 {
        let near = (-solid.half[axis] - from[axis]) / ray[axis];
        let far = (solid.half[axis] - from[axis]) / ray[axis];
        enter = enter.max(near.min(far));
        leave = leave.min(near.max(far));
    }
    (enter <= leave).then_some(enter)
}

/// The nearest visible node under a point of the screen.
fn pick(scene: &Scene, lens: &Lens, point: Pos2) -> Option<u64> {
    let ray = lens.ray(point);
    scene
        .nodes
        .iter()
        .filter(|n| n.visible && !matches!(n.kind, Kind::Text | Kind::Empty))
        .filter_map(|n| {
            let solid = solid(scene, n.id)?;
            let distance = hit(&solid, n.kind == Kind::Circle, lens.eye, ray)?;
            Some((distance, n.id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

/// Draws the objects with the GPU and the texts of the scene over them.
fn paint(
    painter: &egui::Painter,
    scene: &Scene,
    lens: &Lens,
    target: Point,
    time: f32,
    dir: &Path,
) {
    let objects = scene
        .nodes
        .iter()
        .filter(|n| n.visible)
        .filter_map(|node| {
            let form = match node.kind {
                Kind::Rectangle | Kind::Sprite => Form::Box,
                Kind::Circle => Form::Sphere,
                Kind::Text | Kind::Empty => return None,
            };
            let solid = solid(scene, node.id)?;
            let (frame, frames) = node.frame(time);
            let textured = node.kind == Kind::Sprite && textures::valid_name(&node.image);
            Some(Object {
                form,
                center: solid.center,
                size: solid.half.map(|h| h * 2.0),
                yaw: solid.yaw,
                color: node.color,
                picture: textured.then(|| Picture {
                    path: dir.join("assets").join(&node.image),
                    frame,
                    frames,
                }),
            })
        })
        .collect();
    painter.add(render3d::shape(Frame {
        rect: lens.rect,
        eye: lens.eye,
        right: lens.right,
        up: lens.up,
        forward: lens.forward,
        target,
        objects,
    }));
    for node in scene
        .nodes
        .iter()
        .filter(|n| n.visible && n.kind == Kind::Text)
    {
        if let Some((at, depth)) = lens.project(scene.world3(node.id).0) {
            let size = (node.height * lens.focal / depth).clamp(6.0, 200.0);
            let [r, g, b] = node.color;
            painter.text(
                at,
                egui::Align2::CENTER_CENTER,
                &node.text,
                egui::FontId::proportional(size),
                Color32::from_rgb(r, g, b),
            );
        }
    }
}

/// The editing view: drag the selection to move it over the floor, drag
/// anywhere else to circle around, scroll or pinch to get closer.
pub(super) fn show(editor: &mut Editor, ui: &mut egui::Ui) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = response.rect;
    let orbit = &mut editor.orbit;
    if response.hovered() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        orbit.distance = (orbit.distance / (pinch * (scroll * 0.002).exp())).clamp(100.0, 6000.0);
    }
    let lens = Lens::new(orbit, rect);
    if response.drag_started_by(egui::PointerButton::Primary) {
        let pressed = ui.input(|i| i.pointer.press_origin());
        orbit.moving = pressed
            .and_then(|p| pick(&editor.scene, &lens, p))
            .filter(|id| editor.selected == Some(*id));
    }
    if response.dragged() {
        let delta = response.drag_delta();
        match (orbit.moving, response.interact_pointer_pos()) {
            (Some(id), Some(pointer)) => {
                let height = editor.scene.world3(id).0[1];
                let ends = (
                    lens.on_height(pointer - delta, height),
                    lens.on_height(pointer, height),
                );
                if let (Some(from), Some(to)) = ends {
                    editor.scene.shift3(id, sub(to, from));
                }
            }
            _ => {
                orbit.yaw += delta.x * 0.008;
                orbit.pitch = (orbit.pitch + delta.y * 0.008).clamp(-0.2, 1.5);
            }
        }
    }
    if response.drag_stopped() {
        if let Some(node) = orbit.moving.take().and_then(|id| editor.scene.get_mut(id)) {
            let step = if editor.camera.snap { SNAP } else { 1.0 };
            node.x = (node.x / step).round() * step;
            node.z = (node.z / step).round() * step;
        }
    }
    if response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            editor.selected = pick(&editor.scene, &lens, pointer);
        }
    }

    let painter = painter.with_clip_rect(rect);
    let target = editor.orbit.target;
    paint(&painter, &editor.scene, &lens, target, 0.0, &editor.dir);
    let selected = editor.selected.and_then(|id| solid(&editor.scene, id));
    if let Some(solid) = selected {
        for (a, b) in solid.outline() {
            if let (Some(a), Some(b)) = (lens.project(a), lens.project(b)) {
                painter.line_segment([a.0, b.0], Stroke::new(1.5, theme::ACCENT));
            }
        }
    }
}

/// Game screen of a 3D scene, with keyboard and on-screen controls.
pub(super) fn play(runtime: &mut Runtime, dir: &Path, ui: &mut egui::Ui, text: &Text) {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let pad = Pad::read(ui, rect, true, text.jump);
    let input = ui.input(|i| {
        use egui::Key;
        let down = |keys: &[Key]| keys.iter().any(|k| i.key_down(*k));
        Input {
            left: pad.holds(0) || down(&[Key::ArrowLeft, Key::A]),
            right: pad.holds(1) || down(&[Key::ArrowRight, Key::D]),
            jump: pad.holds(2) || down(&[Key::Space]),
            up: pad.holds(3) || down(&[Key::ArrowUp, Key::W]),
            down: pad.holds(4) || down(&[Key::ArrowDown, Key::S]),
        }
    });
    runtime.update(ui.input(|i| i.stable_dt), input);
    ui.ctx().request_repaint();

    let followed = runtime.scene.nodes.iter().find(|n| n.follow);
    let orbit = Orbit {
        yaw: 0.0,
        target: followed.map_or([0.0; 3], |n| runtime.scene.world3(n.id).0),
        ..Orbit::default()
    };
    let lens = Lens::new(&orbit, rect);
    let painter = ui.painter().with_clip_rect(rect);
    let time = runtime.time();
    paint(&painter, &runtime.scene, &lens, orbit.target, time, dir);
    pad.paint(&painter);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Node;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))
    }

    #[test]
    fn the_camera_looks_at_its_target() {
        let orbit = Orbit::default();
        let lens = Lens::new(&orbit, rect());
        let (center, depth) = lens.project([0.0; 3]).unwrap();
        assert!(center.distance(rect().center()) < 0.01);
        assert!((depth - orbit.distance).abs() < 0.1);
        // Higher in the scene is higher on the screen.
        assert!(lens.project([0.0, -50.0, 0.0]).unwrap().0.y < center.y);
        // The line of sight comes back to the point it was drawn from.
        let point = [120.0, 30.0, -40.0];
        let screen = lens.project(point).unwrap().0;
        let back = lens.on_height(screen, 30.0).unwrap();
        assert!(sub(back, point).iter().all(|d| d.abs() < 0.1), "{back:?}");
    }

    #[test]
    fn picks_the_nearest_solid() {
        let mut scene = Scene::default();
        let far = scene.add(Node {
            z: 200.0,
            width: 300.0,
            height: 300.0,
            rotation: 20.0,
            ..Default::default()
        });
        let near = scene.add(Node {
            kind: Kind::Circle,
            width: 80.0,
            ..Default::default()
        });
        let orbit = Orbit {
            yaw: 0.0,
            pitch: 0.0,
            ..Orbit::default()
        };
        let lens = Lens::new(&orbit, rect());
        let middle = rect().center();
        assert_eq!(pick(&scene, &lens, middle), Some(near));
        assert_eq!(
            pick(&scene, &lens, middle + egui::vec2(60.0, 0.0)),
            Some(far)
        );
        assert_eq!(pick(&scene, &lens, Pos2::ZERO), None);
    }
}
