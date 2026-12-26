//! Experimental 3D: boxes, spheres and flat shading, drawn back to front with
//! the interface's own painter so that every platform shows the same.

use std::path::Path;

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke};

use super::{
    textures::Textures,
    viewport::{Pad, BACKDROP, SNAP},
    Editor,
};
use crate::{
    i18n::Text,
    runtime::{Input, Runtime},
    scene::{Kind, Node, Scene},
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
    /// Where each corner falls on the picture of a sprite, from 0 to 1. Boxes
    /// show the whole picture on every side, upright and not mirrored.
    uv: Vec<Pos2>,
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
                    let local = |i: usize, j: usize| {
                        let mut local = [0.0; 3];
                        local[axis] = direction * solid.half[axis];
                        local[u] = solid.half[u] * (2.0 * i as f32 / columns as f32 - 1.0);
                        local[v] = solid.half[v] * (2.0 * j as f32 / rows as f32 - 1.0);
                        local
                    };
                    let corners = [
                        local(column, row),
                        local(column + 1, row),
                        local(column + 1, row + 1),
                        local(column, row + 1),
                    ];
                    out.push(Face {
                        corners: corners.iter().map(|c| solid.point(*c)).collect(),
                        normal,
                        uv: corners
                            .iter()
                            .map(|c| on_picture(axis, direction, solid.half, *c))
                            .collect(),
                    });
                }
            }
        }
    }
}

/// The point of the picture shown at a point of the side of a box.
fn on_picture(axis: usize, direction: f32, half: Point, local: Point) -> Pos2 {
    let part = |side: usize| local[side] / half[side].max(1e-4) / 2.0;
    // Which way is right and down for somebody looking at that side.
    let (right, down) = match axis {
        0 => (part(2) * direction, part(1)),
        1 => (part(0), part(2) * direction),
        _ => (-part(0) * direction, part(1)),
    };
    Pos2::new(0.5 + right, 0.5 + down)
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
            out.push(Face {
                corners,
                normal,
                uv: Vec::new(),
            });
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
    /// The picture of a sprite and the part of it this face shows.
    texture: Option<(egui::TextureId, Vec<Pos2>)>,
}

/// The space and screen area an object takes, to tell which one hides which.
struct Bounds {
    min: Point,
    max: Point,
    screen: Rect,
    depth: f32,
}

/// Whether `a` can cover `b` seen from `eye`, as far as their boxes can tell:
/// `None` when they cross each other or nothing separates them.
fn covers(a: &Bounds, b: &Bounds, eye: Point) -> Option<bool> {
    // Resting on a surface counts as being apart from it.
    const TOUCH: f32 = 0.5;
    for axis in 0..3 {
        for (low, high, answer) in [(a, b, true), (b, a, false)] {
            if low.max[axis] <= high.min[axis] + TOUCH {
                // The camera is on one side of the gap between them.
                if eye[axis] < low.max[axis] {
                    return Some(answer);
                }
                if eye[axis] > high.min[axis] {
                    return Some(!answer);
                }
            }
        }
    }
    None
}

/// The order to paint objects in, so that those in front come last.
fn back_to_front(objects: &[Bounds], eye: Point) -> Vec<usize> {
    let count = objects.len();
    let mut behind = vec![0_usize; count];
    let mut after = vec![Vec::new(); count];
    for i in 0..count {
        for j in i + 1..count {
            let (a, b) = (&objects[i], &objects[j]);
            if !a.screen.intersects(b.screen) {
                continue;
            }
            let i_in_front = covers(a, b, eye).unwrap_or(a.depth < b.depth);
            let (far, near) = if i_in_front { (j, i) } else { (i, j) };
            after[far].push(near);
            behind[near] += 1;
        }
    }
    let mut order = Vec::with_capacity(count);
    let mut done = vec![false; count];
    while order.len() < count {
        // The farthest of those with nothing left behind them. Objects that
        // hide each other in a circle are broken by distance.
        let next = (0..count)
            .filter(|i| !done[*i])
            .min_by(|a, b| {
                (behind[*a] > 0)
                    .cmp(&(behind[*b] > 0))
                    .then(objects[*b].depth.total_cmp(&objects[*a].depth))
            })
            .unwrap_or(0);
        done[next] = true;
        order.push(next);
        for near in &after[next] {
            behind[*near] = behind[*near].saturating_sub(1);
        }
    }
    order
}

/// The visible faces of the scene, farthest first.
fn render(
    scene: &Scene,
    lens: &Lens,
    time: f32,
    mut picture: impl FnMut(&Node) -> Option<egui::TextureId>,
) -> Vec<Drawn> {
    let mut objects = Vec::new();
    let mut bounds = Vec::new();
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
        let texture = match node.kind {
            Kind::Sprite => picture(node),
            _ => None,
        };
        let (frame, frames) = node.frame(time);
        let mut drawn: Vec<Drawn> = Vec::new();
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for face in faces {
            for corner in &face.corners {
                min = std::array::from_fn(|i| min[i].min(corner[i]));
                max = std::array::from_fn(|i| max[i].max(corner[i]));
            }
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
                // A picture keeps its own colours, only darkened by the light.
                color: shade(
                    if texture.is_some() {
                        [255; 3]
                    } else {
                        node.color
                    },
                    face.normal,
                ),
                texture: texture.map(|id| {
                    let uv = face
                        .uv
                        .iter()
                        .map(|p| Pos2::new((frame as f32 + p.x) / frames as f32, p.y));
                    (id, uv.collect())
                }),
            });
        }
        if drawn.is_empty() {
            continue;
        }
        drawn.sort_by(|a, b| b.depth.total_cmp(&a.depth));
        let screen = Rect::from_points(
            &drawn
                .iter()
                .flat_map(|d| d.points.iter().copied())
                .collect::<Vec<_>>(),
        );
        let depth = drawn.iter().map(|d| d.depth).sum::<f32>() / drawn.len() as f32;
        bounds.push(Bounds {
            min,
            max,
            screen,
            depth,
        });
        objects.push(drawn);
    }
    // Comparing every pair is too slow for huge scenes; distance has to do.
    let order = if bounds.len() <= 400 {
        back_to_front(&bounds, lens.eye)
    } else {
        let mut order: Vec<usize> = (0..bounds.len()).collect();
        order.sort_by(|a, b| bounds[*b].depth.total_cmp(&bounds[*a].depth));
        order
    };
    order
        .into_iter()
        .flat_map(|i| std::mem::take(&mut objects[i]))
        .collect()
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
    // Faces that follow each other with the same picture share a mesh.
    let mut mesh = egui::Mesh::default();
    for face in drawn {
        let texture = face.texture.as_ref().map_or_else(Default::default, |t| t.0);
        if texture != mesh.texture_id {
            painter.add(std::mem::replace(
                &mut mesh,
                egui::Mesh::with_texture(texture),
            ));
        }
        let first = mesh.vertices.len() as u32;
        for (i, point) in face.points.iter().enumerate() {
            match &face.texture {
                Some((_, uv)) => mesh.vertices.push(egui::epaint::Vertex {
                    pos: *point,
                    uv: uv[i],
                    color: face.color,
                }),
                None => mesh.colored_vertex(*point, face.color),
            }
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
    let (textures, dir) = (&mut editor.textures, &editor.dir);
    let drawn = render(&editor.scene, &lens, 0.0, |node| {
        let texture = textures.get(ui.ctx(), dir, &node.image);
        texture.map(|t| t.id())
    });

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

    let followed = runtime.scene.nodes.iter().find(|n| n.follow);
    let orbit = Orbit {
        yaw: 0.0,
        target: followed.map_or([0.0; 3], |n| runtime.scene.world3(n.id).0),
        ..Orbit::default()
    };
    let lens = Lens::new(&orbit, rect);
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, BACKDROP);
    let drawn = render(&runtime.scene, &lens, runtime.time(), |node| {
        let texture = textures.get(ui.ctx(), dir, &node.image);
        texture.map(|t| t.id())
    });
    paint(&painter, &runtime.scene, &lens, &drawn);
    pad.paint(&painter);
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn pictures_are_upright_on_the_sides_of_a_box() {
        let half = [10.0, 20.0, 30.0];
        // The side facing the viewer: its top left corner is that of the picture.
        assert_eq!(on_picture(2, -1.0, half, [-10.0, -20.0, -30.0]), Pos2::ZERO);
        // The back is not mirrored for whoever walks around to see it.
        assert_eq!(on_picture(2, 1.0, half, [10.0, -20.0, 30.0]), Pos2::ZERO);
        assert_eq!(on_picture(0, 1.0, half, [10.0, -20.0, -30.0]), Pos2::ZERO);
        // On top, the far edge is the top of the picture.
        assert_eq!(on_picture(1, -1.0, half, [-10.0, -20.0, 30.0]), Pos2::ZERO);
    }

    #[test]
    fn what_stands_on_a_floor_is_painted_after_all_of_it() {
        let mut scene = Scene::default();
        let floor = scene.add(Node {
            y: 100.0,
            width: 640.0,
            height: 20.0,
            depth: 640.0,
            ..Default::default()
        });
        let cube = scene.add(Node {
            y: 40.0,
            ..Default::default()
        });
        let drawn = render(&scene, &Lens::new(&Orbit::default(), rect()), 0.0, |_| None);
        let first_of_cube = drawn.iter().position(|d| d.id == cube).unwrap();
        assert!(drawn[first_of_cube..].iter().all(|d| d.id != floor));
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
        let drawn = render(&scene, &Lens::new(&orbit, rect()), 0.0, |_| None);
        assert_eq!(pick(&drawn, rect().center()), Some(near));
        assert_eq!(
            pick(&drawn, rect().center() + egui::vec2(60.0, 0.0)),
            Some(far)
        );
        assert_eq!(pick(&drawn, Pos2::ZERO), None);
    }
}
