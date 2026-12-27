//! The shapes the renderer draws, one unit wide and centred on the origin.

use eframe::egui::Pos2;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    /// World space: y grows upwards.
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// The point of the picture shown at a point of the side of a box, given in
/// scene space where y grows downwards. Boxes show the whole picture on every
/// side, upright and not mirrored.
fn on_picture(axis: usize, direction: f32, local: [f32; 3]) -> Pos2 {
    // Which way is right and down for somebody looking at that side.
    let (right, down) = match axis {
        0 => (local[2] * direction, local[1]),
        1 => (local[0], local[2] * direction),
        _ => (-local[0] * direction, local[1]),
    };
    Pos2::new(0.5 + right, 0.5 + down)
}

pub fn cube() -> Mesh {
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for direction in [-1.0_f32, 1.0] {
            let first = mesh.vertices.len() as u32;
            for (i, j) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                let mut local = [0.0; 3];
                local[axis] = direction * 0.5;
                local[u] = i;
                local[v] = j;
                let mut normal = [0.0; 3];
                normal[axis] = direction;
                let uv = on_picture(axis, direction, local);
                mesh.vertices.push(Vertex {
                    position: [local[0], -local[1], local[2]],
                    normal: [normal[0], -normal[1], normal[2]],
                    uv: [uv.x, uv.y],
                });
            }
            mesh.indices
                .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
        }
    }
    mesh
}

pub fn sphere() -> Mesh {
    const ROWS: u32 = 24;
    const COLUMNS: u32 = 36;
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for row in 0..=ROWS {
        let down = std::f32::consts::PI * row as f32 / ROWS as f32;
        for column in 0..=COLUMNS {
            let around = std::f32::consts::TAU * column as f32 / COLUMNS as f32;
            let normal = [
                down.sin() * around.cos(),
                down.cos(),
                down.sin() * around.sin(),
            ];
            mesh.vertices.push(Vertex {
                position: normal.map(|c| c * 0.5),
                normal,
                uv: [column as f32 / COLUMNS as f32, row as f32 / ROWS as f32],
            });
        }
    }
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let a = row * (COLUMNS + 1) + column;
            let b = a + COLUMNS + 1;
            mesh.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    mesh
}

/// A surface made of rings of points, joined into triangles. `point` gives the
/// position and normal at `column` around and `row` from top to bottom.
fn rings(rows: u32, columns: u32, point: impl Fn(f32, f32) -> ([f32; 3], [f32; 3])) -> Mesh {
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for row in 0..=rows {
        for column in 0..=columns {
            let uv = [column as f32 / columns as f32, row as f32 / rows as f32];
            let (position, normal) = point(uv[0] * std::f32::consts::TAU, uv[1]);
            let length = normal.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
            mesh.vertices.push(Vertex {
                position,
                normal: normal.map(|c| c / length),
                uv,
            });
        }
    }
    for row in 0..rows {
        for column in 0..columns {
            let a = row * (columns + 1) + column;
            let b = a + columns + 1;
            mesh.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    mesh
}

impl Mesh {
    fn add(&mut self, other: Mesh) {
        let first = self.vertices.len() as u32;
        self.vertices.extend(other.vertices);
        self.indices
            .extend(other.indices.into_iter().map(|i| i + first));
    }
}

/// A flat circle closing the top or bottom of a shape.
fn cap(columns: u32, height: f32) -> Mesh {
    rings(1, columns, |around, row| {
        let radius = 0.5 * row;
        (
            [radius * around.cos(), height, radius * around.sin()],
            [0.0, height.signum(), 0.0],
        )
    })
}

pub fn cylinder() -> Mesh {
    const COLUMNS: u32 = 40;
    let mut mesh = rings(1, COLUMNS, |around, row| {
        let (sin, cos) = around.sin_cos();
        ([0.5 * cos, 0.5 - row, 0.5 * sin], [cos, 0.0, sin])
    });
    mesh.add(cap(COLUMNS, 0.5));
    mesh.add(cap(COLUMNS, -0.5));
    mesh
}

pub fn cone() -> Mesh {
    const COLUMNS: u32 = 40;
    let mut mesh = rings(8, COLUMNS, |around, row| {
        let (sin, cos) = around.sin_cos();
        let radius = 0.5 * row;
        ([radius * cos, 0.5 - row, radius * sin], [cos, 0.5, sin])
    });
    mesh.add(cap(COLUMNS, -0.5));
    mesh
}

/// A ring lying flat, stretched to fill its box.
pub fn torus() -> Mesh {
    const RING: f32 = 0.35;
    const TUBE: f32 = 0.15;
    rings(20, 40, |around, row| {
        let (sin, cos) = around.sin_cos();
        let (up, out) = (row * std::f32::consts::TAU).sin_cos();
        let radius = RING + TUBE * out;
        (
            [radius * cos, 0.5 * up, radius * sin],
            [out * cos / TUBE, up / 0.5, out * sin / TUBE],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_upright_on_the_sides_of_a_box() {
        // The side facing the viewer: its top left corner is that of the picture.
        assert_eq!(on_picture(2, -1.0, [-0.5, -0.5, -0.5]), Pos2::ZERO);
        // The back is not mirrored for whoever walks around to see it.
        assert_eq!(on_picture(2, 1.0, [0.5, -0.5, 0.5]), Pos2::ZERO);
        assert_eq!(on_picture(0, 1.0, [0.5, -0.5, -0.5]), Pos2::ZERO);
        // On top, the far edge is the top of the picture.
        assert_eq!(on_picture(1, -1.0, [-0.5, -0.5, 0.5]), Pos2::ZERO);
    }

    #[test]
    fn shapes_fit_their_unit_box_and_indices_their_vertices() {
        for mesh in [cube(), sphere(), cylinder(), cone(), torus()] {
            let count = mesh.vertices.len() as u32;
            assert!(mesh.indices.iter().all(|i| *i < count));
            for vertex in &mesh.vertices {
                assert!(vertex.position.iter().all(|c| c.abs() <= 0.5001));
                let length: f32 = vertex.normal.iter().map(|c| c * c).sum();
                assert!((length - 1.0).abs() < 0.001);
            }
        }
    }
}
