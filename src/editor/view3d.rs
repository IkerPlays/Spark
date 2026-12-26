//! Experimental 3D: boxes, spheres and flat shading, drawn back to front with
//! the interface's own painter so that every platform shows the same.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke};

use super::{
    viewport::{Pad, BACKDROP, SNAP},
    Editor,
};
use crate::{
    i18n::Text,
    runtime::{Input, Runtime},
    scene::{Kind, Scene},
    theme,
};

/// Scene points are x to the right, y down and z away from the viewer.
type Point = [f32; 3];

/// Faces are cut into pieces of at most this size, so that sorting them by
/// distance stays right next to something as large as a floor.
const TILE: f32 = 80.0;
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
    middle: Pos2,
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
            middle: rect.center(),
            // About 50 degrees from top to bottom.
            focal: rect.height() * 1.07,
        }
    }

    /// Screen position and depth of a point in front of the camera.
    fn project(&self, point: Point) -> Option<(Pos2, f32)> {
        let from = sub(point, self.eye);
        let depth = dot(from, self.forward);
        (depth > NEAR).then(|| {
            let scale = self.focal / depth;
            let offset = egui::vec2(dot(from, self.right), -dot(from, self.up)) * scale;
            (self.middle + offset, depth)
        })
    }

    /// Where the line of sight through a screen point crosses the height `y`.
    fn on_height(&self, screen: Pos2, y: f32) -> Option<Point> {
        let offset = (screen - self.middle) / self.focal;
        let ray: Point = std::array::from_fn(|i| {
            self.forward[i] + self.right[i] * offset.x - self.up[i] * offset.y
        });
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

/// A flat piece of a surface and the direction it faces.
struct Face {
    corners: Vec<Point>,
    normal: Point,
}

fn box_faces(solid: &Solid, out: &mut Vec<Face>) {
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let pieces = |side: usize| ((solid.half[side] * 2.0 / TILE).ceil() as usize).clamp(1, 10);
        let (columns, rows) = (pieces(u), pieces(v));
        for direction in [-1.0, 1.0] {
            let turned = |local: Point| sub(solid.point(local), solid.center);
            let mut outward = [0.0; 3];
            outward[axis] = direction;
            let normal = turned(outward);
            for column in 0..columns {
                for row in 0..rows {
                    let at = |i: usize, j: usize| {
                        let mut local = [0.0; 3];
                        local[axis] = direction * solid.half[axis];
                        local[u] = solid.half[u] * (2.0 * i as f32 / columns as f32 - 1.0);
                        local[v] = solid.half[v] * (2.0 * j as f32 / rows as f32 - 1.0);
                        solid.point(local)
                    };
                    out.push(Face {
                        corners: vec![
                            at(column, row),
                            at(column + 1, row),
                            at(column + 1, row + 1),
                            at(column, row + 1),
                        ],
                        normal,
                    });
                }
            }
        }
    }
}

fn sphere_faces(solid: &Solid, out: &mut Vec<Face>) {
    const ROWS: usize = 8;
    const COLUMNS: usize = 14;
    let radius = solid.half[0];
    let at = |row: usize, column: usize| {
        let down = std::f32::consts::PI * row as f32 / ROWS as f32;
        let around = std::f32::consts::TAU * column as f32 / COLUMNS as f32;
        [
            down.sin() * around.cos(),
            -down.cos(),
            down.sin() * around.sin(),
        ]
    };
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let ring = [
                at(row, column),
                at(row, column + 1),
                at(row + 1, column + 1),
                at(row + 1, column),
            ];
            let middle = std::array::from_fn(|i| ring.iter().map(|p| p[i]).sum::<f32>() / 4.0);
            let normal = sub(solid.point(middle), solid.center);
            let mut corners: Vec<Point> = ring
                .iter()
                .map(|p| solid.point(p.map(|c| c * radius)))
                .collect();
            // At the poles two corners are the same point, which would leave
            // spikes when the outline is drawn.
            corners.dedup_by(|a, b| {
                let gap = sub(*a, *b);
                dot(gap, gap) < 0.01
            });
            out.push(Face { corners, normal });
        }
    }
}

/// Brightness of a surface, lit from above and a little to the side.
fn shade(color: [u8; 3], normal: Point) -> Color32 {
    const LIGHT: Point = [-0.40, -0.82, -0.41];
    let length = dot(normal, normal).sqrt().max(1e-4);
    let lit = 0.45 + 0.55 * (dot(normal, LIGHT) / length).max(0.0);
    let [r, g, b] = color.map(|c| (f32::from(c) * lit) as u8);
    Color32::from_rgb(r, g, b)
}

/// A face as it lands on the screen.
struct Drawn {
    id: u64,
    points: Vec<Pos2>,
    depth: f32,
    color: Color32,
}

/// The visible faces of the scene, farthest first.
fn render(scene: &Scene, lens: &Lens) -> Vec<Drawn> {
    let mut drawn = Vec::new();
    for node in scene.nodes.iter().filter(|n| n.visible) {
        let Some(solid) = solid(scene, node.id) else {
            continue;
        };
        let mut faces = Vec::new();
        match node.kind {
            Kind::Rectangle | Kind::Sprite => box_faces(&solid, &mut faces),
            Kind::Circle => sphere_faces(&solid, &mut faces),
            Kind::Text | Kind::Empty => continue,
        }
        for face in faces {
            // Faces turned away from the camera are never seen.
            if dot(face.normal, sub(lens.eye, face.corners[0])) <= 0.0 {
                continue;
            }
            let Some(projected) = face
                .corners
                .iter()
                .map(|p| lens.project(*p))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            drawn.push(Drawn {
                id: node.id,
                depth: projected.iter().map(|p| p.1).sum::<f32>() / projected.len() as f32,
                points: projected.into_iter().map(|p| p.0).collect(),
                color: shade(node.color, face.normal),
            });
        }
    }
    drawn.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    drawn
}

/// Whether a point is inside a convex polygon, whichever way it winds.
fn inside(polygon: &[Pos2], point: Pos2) -> bool {
    let mut sides = (false, false);
    for (i, a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let cross = (b - *a).x * (point - *a).y - (b - *a).y * (point - *a).x;
        sides.0 |= cross > 0.0;
        sides.1 |= cross < 0.0;
    }
    sides.0 != sides.1
}

fn pick(drawn: &[Drawn], point: Pos2) -> Option<u64> {
    let hit = drawn.iter().rev().find(|d| inside(&d.points, point));
    hit.map(|d| d.id)
}

fn paint(painter: &egui::Painter, scene: &Scene, lens: &Lens, drawn: &[Drawn]) {
    // A bare mesh has no smoothed edges, which would leave seams between
    // pieces and spikes on the very thin ones.
    let mut mesh = egui::Mesh::default();
    for face in drawn {
        let first = mesh.vertices.len() as u32;
        for point in &face.points {
            mesh.colored_vertex(*point, face.color);
        }
        for corner in 2..face.points.len() as u32 {
            mesh.add_triangle(first, first + corner - 1, first + corner);
        }
    }
    painter.add(mesh);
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
    let drawn = render(&editor.scene, &lens);

    if response.drag_started_by(egui::PointerButton::Primary) {
        let pressed = ui.input(|i| i.pointer.press_origin());
        orbit.moving = pressed
            .and_then(|p| pick(&drawn, p))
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
            editor.selected = pick(&drawn, pointer);
        }
    }

    let painter = painter.with_clip_rect(rect);
    painter.rect_filled(rect, 6.0, BACKDROP);
    paint(&painter, &editor.scene, &lens, &drawn);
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
pub(super) fn play(runtime: &mut Runtime, ui: &mut egui::Ui, text: &Text) {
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
    painter.rect_filled(rect, 0.0, BACKDROP);
    paint(
        &painter,
        &runtime.scene,
        &lens,
        &render(&runtime.scene, &lens),
    );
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
    fn draws_and_picks_the_nearest_solid() {
        let mut scene = Scene::default();
        let far = scene.add(Node {
            z: 200.0,
            width: 300.0,
            height: 300.0,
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
        let drawn = render(&scene, &Lens::new(&orbit, rect()));
        assert_eq!(pick(&drawn, rect().center()), Some(near));
        assert_eq!(
            pick(&drawn, rect().center() + egui::vec2(60.0, 0.0)),
            Some(far)
        );
        assert_eq!(pick(&drawn, Pos2::ZERO), None);
    }
}
