//! The 3D views of the editor and of the game: camera, picking and controls.

use std::path::Path;

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke};

use super::{
    gizmo::{Gizmo, Handle},
    textures::{self, Textures},
    viewport::{self, Pad, SNAP},
    Editor,
};
use crate::{
    i18n::Text,
    icons::{self, Icon},
    particles,
    render3d::{self, Form, Frame, Light, Object, Picture},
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
    /// What a drag holds, if it did not start on empty space.
    grab: Option<Grab>,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: 0.5,
            pitch: 0.5,
            distance: 900.0,
            target: [0.0; 3],
            grab: None,
        }
    }
}

/// A node being dragged, or one of the handles around it.
#[derive(Clone, Copy)]
enum Grab {
    Node(u64),
    Handle(u64, Handle),
}

/// The handles of a node as this camera sees them.
fn gizmo(scene: &Scene, id: u64, lens: &Lens) -> Option<Gizmo> {
    scene.get(id)?;
    let center = scene.world3(id).0;
    let (_, depth) = lens.project(center)?;
    Gizmo::new(center, depth / lens.focal, |p| lens.project(p).map(|s| s.0))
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
        let target = orbit.target;
        let mut lens = Self::at([0.0; 3], orbit.yaw, orbit.pitch, render3d::FOCAL, rect);
        lens.eye = std::array::from_fn(|i| target[i] - lens.forward[i] * orbit.distance);
        lens
    }

    /// A camera at `eye`, turned by `yaw` and looking `pitch` down, in radians.
    fn at(eye: Point, yaw: f32, pitch: f32, ratio: f32, rect: Rect) -> Self {
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let (sin_pitch, cos_pitch) = pitch.sin_cos();
        // y grows downwards, so looking down is a positive y.
        Self {
            eye,
            right: [cos_yaw, 0.0, -sin_yaw],
            up: [sin_yaw * sin_pitch, -cos_pitch, cos_yaw * sin_pitch],
            forward: [sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch],
            rect,
            focal: rect.height() * ratio,
        }
    }

    /// The view through the first visible camera of a scene, if it has one.
    fn of_scene(scene: &Scene, rect: Rect) -> Option<Self> {
        let node = scene
            .nodes
            .iter()
            .find(|n| n.visible && n.kind == Kind::Camera)?;
        let (eye, yaw, _) = scene.world3(node.id);
        let fov = node.fov.clamp(20.0, 120.0).to_radians();
        // Nodes turn the other way around the vertical axis than `yaw` here.
        Some(Self::at(
            eye,
            -yaw.to_radians(),
            node.pitch.clamp(-89.0, 89.0).to_radians(),
            0.5 / (fov / 2.0).tan(),
            rect,
        ))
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
        Kind::Light | Kind::Camera | Kind::Instance | Kind::Particles => (40.0, 40.0, 40.0),
        Kind::Rectangle
        | Kind::Sprite
        | Kind::Cylinder
        | Kind::Cone
        | Kind::Torus
        | Kind::Model => (node.width, node.height, node.depth),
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
        .filter(|n| n.visible && !n.hud && !matches!(n.kind, Kind::Text | Kind::Empty))
        // Lights and cameras are only drawn, and picked, while editing.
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
    // Particles move even while the rest of the editor stands still.
    clock: f32,
    dir: &Path,
) {
    let mut lights = Vec::new();
    let mut objects = Vec::new();
    for node in scene.nodes.iter().filter(|n| n.visible && !n.hud) {
        if node.kind == Kind::Light {
            lights.push(Light {
                position: scene.world3(node.id).0,
                color: node.color,
                energy: node.energy,
                range: node.range,
            });
        }
        let form = match node.kind {
            Kind::Rectangle | Kind::Sprite => Form::Box,
            Kind::Circle => Form::Sphere,
            Kind::Cylinder => Form::Cylinder,
            Kind::Cone => Form::Cone,
            Kind::Torus => Form::Torus,
            Kind::Model => Form::Model,
            Kind::Particles => {
                let (center, _, scale) = scene.world3(node.id);
                for particle in particles::at(node, clock) {
                    objects.push(Object {
                        form: Form::Box,
                        center: std::array::from_fn(|i| center[i] + particle.offset[i] * scale),
                        size: [node.width * particle.size * scale; 3],
                        yaw: 45.0,
                        color: node.color,
                        picture: None,
                        metallic: 0.0,
                        roughness: 1.0,
                        emission: 0.8,
                        model: None,
                        clip: String::new(),
                    });
                }
                continue;
            }
            Kind::Text | Kind::Empty | Kind::Light | Kind::Camera | Kind::Instance => continue,
        };
        let Some(solid) = solid(scene, node.id) else {
            continue;
        };
        let (frame, frames) = node.frame(time);
        let textured = node.kind != Kind::Model && textures::valid_name(&node.image);
        // Sprites keep their own colours; other shapes and models are tinted.
        let color = if textured && node.kind == Kind::Sprite {
            [255; 3]
        } else {
            node.color
        };
        objects.push(Object {
            form,
            center: solid.center,
            size: solid.half.map(|h| h * 2.0),
            yaw: solid.yaw,
            color,
            picture: textured.then(|| Picture {
                path: dir.join("assets").join(&node.image),
                frame,
                frames,
            }),
            metallic: node.metallic,
            roughness: node.roughness,
            emission: node.emission,
            model: crate::model::is_model(&node.model)
                .then(|| dir.join("assets").join(&node.model)),
            clip: node.clip.clone(),
        });
    }
    painter.add(render3d::shape(Frame {
        rect: lens.rect,
        eye: lens.eye,
        right: lens.right,
        up: lens.up,
        forward: lens.forward,
        target,
        focal: lens.focal / lens.rect.height().max(1.0),
        environment: scene.environment.clone(),
        lights,
        time: clock,
        objects,
    }));
    for node in scene
        .nodes
        .iter()
        .filter(|n| n.visible && !n.hud && n.kind == Kind::Text)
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

/// Marks where the lights and cameras are, which are not seen in the game.
fn paint_helpers(painter: &egui::Painter, scene: &Scene, lens: &Lens) {
    for node in scene.nodes.iter().filter(|n| n.visible) {
        let icon = match node.kind {
            Kind::Light => Icon::Light,
            Kind::Camera => Icon::Camera,
            Kind::Instance => Icon::Group,
            Kind::Particles => Icon::Particles,
            _ => continue,
        };
        let Some((at, _)) = lens.project(scene.world3(node.id).0) else {
            continue;
        };
        let rect = Rect::from_center_size(at, egui::Vec2::splat(22.0));
        painter.circle_filled(at, 15.0, Color32::from_black_alpha(120));
        let [r, g, b] = node.color;
        let color = match node.kind {
            Kind::Light => Color32::from_rgb(r, g, b),
            _ => Color32::WHITE,
        };
        icons::paint(painter, rect, icon, color);
    }
}

/// The edges of what a camera sees, up to a short way in front of it.
fn view_edges(scene: &Scene, id: u64) -> Option<[(Point, Point); 8]> {
    let node = scene.get(id).filter(|n| n.kind == Kind::Camera)?;
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(160.0, 90.0));
    let (eye, yaw, _) = scene.world3(id);
    let ratio = 0.5 / (node.fov.clamp(20.0, 120.0).to_radians() / 2.0).tan();
    let pitch = node.pitch.clamp(-89.0, 89.0).to_radians();
    let lens = Lens::at(eye, -yaw.to_radians(), pitch, ratio, screen);
    let corners = [
        screen.left_top(),
        screen.right_top(),
        screen.right_bottom(),
        screen.left_bottom(),
    ]
    .map(|corner| {
        let ray = lens.ray(corner);
        std::array::from_fn(|i| eye[i] + ray[i] * 220.0)
    });
    Some(std::array::from_fn(|i| {
        if i < 4 {
            (eye, corners[i])
        } else {
            (corners[i % 4], corners[(i + 1) % 4])
        }
    }))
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
    let clock = ui.input(|i| i.time) as f32;
    let (shown, owners) = editor.shown(clock);
    let orbit = &mut editor.orbit;
    let owner = |id: u64| owners.get(&id).copied().unwrap_or(id);
    let primary = egui::PointerButton::Primary;
    if response.drag_started_by(primary) {
        let pressed = ui.input(|i| i.pointer.press_origin());
        let selected = editor.selected;
        orbit.grab = pressed.and_then(|press| {
            // The handles of the selection win over the nodes behind them.
            let handle = selected.and_then(|id| {
                let held = gizmo(&editor.scene, id, &lens)?.pick(press)?;
                Some(Grab::Handle(id, held))
            });
            handle.or_else(|| {
                let under = pick(&shown, &lens, press).map(owner);
                under.filter(|id| selected == Some(*id)).map(Grab::Node)
            })
        });
    }
    if response.dragged() {
        let delta = response.drag_delta();
        let pointer = response.interact_pointer_pos();
        match orbit.grab.filter(|_| response.dragged_by(primary)) {
            Some(Grab::Node(id)) => {
                let height = editor.scene.world3(id).0[1];
                let ends =
                    pointer.map(|p| (lens.on_height(p - delta, height), lens.on_height(p, height)));
                if let Some((Some(from), Some(to))) = ends {
                    editor.scene.shift3(id, sub(to, from));
                }
            }
            Some(Grab::Handle(id, handle)) => {
                if let (Some(held), Some(to)) = (gizmo(&editor.scene, id, &lens), pointer) {
                    let from = to - delta;
                    match handle {
                        Handle::Axis(axis) => editor.scene.shift3(id, held.slide(axis, delta)),
                        Handle::Scale => {
                            if let Some(node) = editor.scene.get_mut(id) {
                                node.scale = (node.scale * held.stretch(from, to)).max(0.05);
                            }
                        }
                        Handle::Turn => {
                            let center = editor.scene.world3(id).0;
                            // Angles on the floor plane through the node.
                            let angle = |p: Pos2| {
                                let at = lens.on_height(p, center[1])?;
                                Some((at[2] - center[2]).atan2(at[0] - center[0]).to_degrees())
                            };
                            if let (Some(a), Some(b)) = (angle(from), angle(to)) {
                                let turned = (b - a + 180.0).rem_euclid(360.0) - 180.0;
                                if let Some(node) = editor.scene.get_mut(id) {
                                    node.rotation += turned;
                                }
                            }
                        }
                    }
                }
            }
            // The other mouse buttons slide the view; the first one turns it.
            None if !response.dragged_by(primary) => {
                let units = orbit.distance / lens.focal;
                orbit.target = std::array::from_fn(|i| {
                    orbit.target[i] - (lens.right[i] * delta.x - lens.up[i] * delta.y) * units
                });
            }
            None => {
                orbit.yaw += delta.x * 0.008;
                orbit.pitch = (orbit.pitch + delta.y * 0.008).clamp(-0.2, 1.5);
            }
        }
    }
    if response.drag_stopped() {
        if let Some(grab) = orbit.grab.take() {
            let snap = editor.camera.snap;
            let (Grab::Node(id) | Grab::Handle(id, _)) = grab;
            if let Some(node) = editor.scene.get_mut(id) {
                // Whole numbers are easier to read in the inspector.
                let step = if snap { SNAP } else { 1.0 };
                let round = |v: f32, step: f32| (v / step).round() * step;
                match grab {
                    Grab::Node(_) => {
                        (node.x, node.z) = (round(node.x, step), round(node.z, step));
                    }
                    Grab::Handle(_, Handle::Axis(_)) => {
                        (node.x, node.y) = (round(node.x, 1.0), round(node.y, 1.0));
                        node.z = round(node.z, 1.0);
                    }
                    Grab::Handle(_, Handle::Turn) => {
                        node.rotation = round(node.rotation, if snap { 15.0 } else { 1.0 });
                    }
                    Grab::Handle(_, Handle::Scale) => node.scale = round(node.scale, 0.01),
                }
            }
        }
    }
    if response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            editor.selected = pick(&shown, &lens, pointer).map(owner);
        }
    }

    let painter = painter.with_clip_rect(rect);
    let target = editor.orbit.target;
    paint(&painter, &shown, &lens, target, clock, clock, &editor.dir);
    let moving = |n: &crate::scene::Node| n.kind == Kind::Particles || !n.clip.is_empty();
    if editor.preview || shown.nodes.iter().any(moving) {
        ui.ctx().request_repaint();
    }
    paint_helpers(&painter, &editor.scene, &lens);
    viewport::overlay(
        &painter,
        rect,
        &shown,
        &mut editor.textures,
        &editor.dir,
        clock,
    );
    let line = |a, b| {
        if let (Some(a), Some(b)) = (lens.project(a), lens.project(b)) {
            painter.line_segment([a.0, b.0], Stroke::new(1.5, theme::ACCENT));
        }
    };
    if let Some(edges) = editor.selected.and_then(|id| view_edges(&editor.scene, id)) {
        edges.into_iter().for_each(|(a, b)| line(a, b));
    }
    let selected = editor.selected.and_then(|id| solid(&editor.scene, id));
    if let Some(solid) = selected {
        solid.outline().into_iter().for_each(|(a, b)| line(a, b));
    }
    if let Some(handles) = editor
        .selected
        .and_then(|id| gizmo(&editor.scene, id, &lens))
    {
        handles.paint(&painter);
    }
}

/// Game screen of a 3D scene, with keyboard and on-screen controls.
pub(super) fn play(
    runtime: &mut Runtime,
    textures: &mut Textures,
    dir: &Path,
    ui: &mut egui::Ui,
    text: &Text,
) {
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

    // Without a camera of its own, the game is seen from behind what it follows.
    let followed = runtime.scene.nodes.iter().find(|n| n.follow);
    let orbit = Orbit {
        yaw: 0.0,
        target: followed.map_or([0.0; 3], |n| runtime.scene.world3(n.id).0),
        ..Orbit::default()
    };
    let (lens, target) = match Lens::of_scene(&runtime.scene, rect) {
        Some(lens) => {
            let ahead = std::array::from_fn(|i| lens.eye[i] + lens.forward[i] * 600.0);
            (lens, ahead)
        }
        None => (Lens::new(&orbit, rect), orbit.target),
    };
    let painter = ui.painter().with_clip_rect(rect);
    let time = runtime.time();
    paint(&painter, &runtime.scene, &lens, target, time, time, dir);
    viewport::overlay(&painter, rect, &runtime.scene, textures, dir, time);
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
    fn a_camera_node_looks_where_it_points() {
        let mut scene = Scene::default();
        scene.add(Node {
            kind: Kind::Camera,
            z: -500.0,
            rotation: 90.0,
            ..Default::default()
        });
        let lens = Lens::of_scene(&scene, rect()).unwrap();
        // Turning a node takes what is ahead of it, along z, towards -x.
        assert!(
            sub(lens.forward, [-1.0, 0.0, 0.0])
                .iter()
                .all(|d| d.abs() < 0.001),
            "{:?}",
            lens.forward
        );
        assert_eq!(lens.eye, [0.0, 0.0, -500.0]);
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
