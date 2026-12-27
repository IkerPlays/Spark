//! Reads 3D models: glTF (`.glb`, `.gltf`) and Wavefront `.obj` with its `.mtl`.
//! Whatever their size, they come out centred and one unit wide, high and deep,
//! so that a node stretches them like any other shape.

use std::{collections::HashMap, fs, path::Path};

use glam::{Mat3, Mat4, Quat, Vec3};

use crate::rig::{self, Bone, Clip, Rig, Skin, Source, Track, Values};

pub const EXTENSIONS: [&str; 3] = ["glb", "gltf", "obj"];
/// Larger files would freeze the app for too long.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// The longest side a model gets when it is added to a scene.
const STARTING_SIZE: f32 = 150.0;

pub fn is_model(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    /// World space: y grows upwards and z away from the viewer.
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Four bytes a pixel.
    pub pixels: Vec<u8>,
}

/// The triangles of a model that share a material.
pub struct Part {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub color: [u8; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub image: Option<Image>,
}

pub struct Model {
    pub parts: Vec<Part>,
    /// Width, height and depth it had in its file.
    pub size: [f32; 3],
    /// Present when the model can move.
    pub rig: Option<Rig>,
}

impl Model {
    /// Width, height and depth for a new node, keeping the proportions.
    pub fn starting_size(&self) -> [f32; 3] {
        let longest = self.size.iter().fold(1e-6_f32, |a, b| a.max(*b));
        self.size
            .map(|side| (side / longest * STARTING_SIZE).max(1.0))
    }
}

pub fn load(path: &Path) -> Result<Model, String> {
    let length = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if length > MAX_BYTES {
        return Err("the file is too large".into());
    }
    let obj = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("obj"));
    let (parts, rig) = if obj {
        (load_obj(path)?, None)
    } else {
        load_gltf(path)?
    };
    fit(parts, rig)
}

/// Centres the model and makes its box one unit on every side.
fn fit(mut parts: Vec<Part>, mut rig: Option<Rig>) -> Result<Model, String> {
    // Empty parts are dropped together with what moves them.
    let kept: Vec<bool> = parts.iter().map(|p| !p.indices.is_empty()).collect();
    let mut keep = kept.iter();
    parts.retain(|_| keep.next() == Some(&true));
    if let Some(rig) = &mut rig {
        let mut keep = kept.iter();
        rig.sources.retain(|_| keep.next() == Some(&true));
    }
    let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
    for part in &parts {
        for index in &part.indices {
            let point = part
                .vertices
                .get(*index as usize)
                .map(|v| Vec3::from(v.position))
                .ok_or("a triangle uses a point that is not there")?;
            (min, max) = (min.min(point), max.max(point));
        }
    }
    let size = max - min;
    if parts.is_empty() || !size.is_finite() {
        return Err("there is nothing to show in it".into());
    }
    let center = (min + max) / 2.0;
    // A flat model keeps a thin box.
    let size = size.max(Vec3::splat(size.max_element().max(1e-6) * 0.001));
    for part in &mut parts {
        for vertex in &mut part.vertices {
            rig::fit_vertex(vertex, center, size);
        }
    }
    if let Some(rig) = &mut rig {
        (rig.center, rig.size) = (center, size);
    }
    Ok(Model {
        parts,
        rig,
        size: size.into(),
    })
}

/// Gives the vertices the normals of the triangles around them.
fn smooth_normals(vertices: &mut [Vertex], indices: &[u32]) {
    let mut sums = vec![Vec3::ZERO; vertices.len()];
    for triangle in indices.as_chunks::<3>().0 {
        let corner = |i: usize| {
            vertices
                .get(triangle[i] as usize)
                .map(|v| Vec3::from(v.position))
        };
        if let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) {
            // Positions are mirrored in z, which turns the triangles around.
            let normal = (c - a).cross(b - a);
            for index in triangle {
                sums[*index as usize] += normal;
            }
        }
    }
    for (vertex, sum) in vertices.iter_mut().zip(sums) {
        vertex.normal = sum.normalize_or_zero().into();
    }
}

fn load_gltf(path: &Path) -> Result<(Vec<Part>, Option<Rig>), String> {
    let (document, buffers, images) = gltf::import(path).map_err(|e| e.to_string())?;
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .ok_or("the file has no scene")?;
    let mut parts = Vec::new();
    // A model that moves also keeps what is needed to pose it.
    let moving = document.animations().next().is_some() || document.skins().next().is_some();
    let mut sources: Vec<Source> = Vec::new();
    let mut pending: Vec<(gltf::Node<'_>, Mat4)> =
        scene.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
    // A file that loops back on itself stops here.
    let mut visits = 0;
    while let Some((node, parent)) = pending.pop() {
        visits += 1;
        if visits > 10_000 {
            break;
        }
        let transform = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        pending.extend(node.children().map(|child| (child, transform)));
        let Some(mesh) = node.mesh() else {
            continue;
        };
        let turn = Mat3::from_mat4(transform).inverse().transpose();
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = primitive.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            // glTF has z towards the viewer; here it goes away.
            let mirror = Vec3::new(1.0, 1.0, -1.0);
            let mut vertices: Vec<Vertex> = positions
                .map(|p| Vertex {
                    position: (transform.transform_point3(p.into()) * mirror).into(),
                    normal: [0.0; 3],
                    uv: [0.0; 2],
                })
                .collect();
            let indices: Vec<u32> = match reader.read_indices() {
                Some(indices) => indices.into_u32().collect(),
                None => (0..vertices.len() as u32).collect(),
            };
            if let Some(uvs) = reader.read_tex_coords(0) {
                for (vertex, uv) in vertices.iter_mut().zip(uvs.into_f32()) {
                    vertex.uv = uv;
                }
            }
            if moving {
                let count = vertices.len();
                let mut source = Source {
                    node: node.index(),
                    skin: node.skin().map(|s| s.index()),
                    positions: reader
                        .read_positions()
                        .map_or_else(Vec::new, |p| p.map(Vec3::from).collect()),
                    normals: reader
                        .read_normals()
                        .map_or_else(Vec::new, |n| n.map(Vec3::from).collect()),
                    uvs: reader
                        .read_tex_coords(0)
                        .map_or_else(Vec::new, |t| t.into_f32().collect()),
                    joints: reader
                        .read_joints(0)
                        .map_or_else(Vec::new, |j| j.into_u16().collect()),
                    weights: reader
                        .read_weights(0)
                        .map_or_else(Vec::new, |w| w.into_f32().collect()),
                };
                if source.normals.len() != count {
                    source.normals = smooth_source(&source.positions, &indices);
                }
                sources.push(source);
            }
            match reader.read_normals() {
                Some(normals) => {
                    for (vertex, n) in vertices.iter_mut().zip(normals) {
                        vertex.normal =
                            ((turn * Vec3::from(n)).normalize_or_zero() * mirror).into();
                    }
                }
                None => smooth_normals(&mut vertices, &indices),
            }
            let material = primitive.material().pbr_metallic_roughness();
            let [r, g, b, _] = material.base_color_factor();
            let image = material
                .base_color_texture()
                .and_then(|t| images.get(t.texture().source().index()))
                .and_then(rgba);
            parts.push(Part {
                vertices,
                indices,
                // Factors are amounts of light; colors are stored as shown.
                color: [r, g, b].map(|c| (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8),
                metallic: material.metallic_factor(),
                roughness: material.roughness_factor(),
                image,
            });
        }
    }
    if !moving {
        return Ok((parts, None));
    }
    let rig = build_rig(&document, &buffers, sources);
    // The pose at rest is what the bones say, not the node of the mesh.
    for (part, vertices) in parts.iter_mut().zip(rig.raw_pose(None, 0.0)) {
        part.vertices = vertices;
    }
    Ok((parts, Some(rig)))
}

/// Normals for a part that moves and brings none, in the space of the file.
fn smooth_source(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut sums = vec![Vec3::ZERO; positions.len()];
    for triangle in indices.as_chunks::<3>().0 {
        let at = |i: usize| positions.get(triangle[i] as usize).copied();
        if let (Some(a), Some(b), Some(c)) = (at(0), at(1), at(2)) {
            let normal = (b - a).cross(c - a);
            for index in triangle {
                sums[*index as usize] += normal;
            }
        }
    }
    sums.into_iter().map(Vec3::normalize_or_zero).collect()
}

fn build_rig(
    document: &gltf::Document,
    buffers: &[gltf::buffer::Data],
    sources: Vec<Source>,
) -> Rig {
    let data = |b: gltf::Buffer<'_>| buffers.get(b.index()).map(|d| &d.0[..]);
    let mut bones: Vec<Bone> = document
        .nodes()
        .map(|node| {
            let (translation, rotation, scale) = node.transform().decomposed();
            Bone {
                parent: None,
                translation: translation.into(),
                rotation: Quat::from_array(rotation),
                scale: scale.into(),
            }
        })
        .collect();
    for node in document.nodes() {
        for child in node.children() {
            if let Some(bone) = bones.get_mut(child.index()) {
                bone.parent = Some(node.index());
            }
        }
    }
    let skins = document
        .skins()
        .map(|skin| Skin {
            joints: skin.joints().map(|j| j.index()).collect(),
            inverse: skin
                .reader(data)
                .read_inverse_bind_matrices()
                .map_or_else(Vec::new, |m| {
                    m.map(|m| Mat4::from_cols_array_2d(&m)).collect()
                }),
        })
        .collect();
    let clips = document
        .animations()
        .enumerate()
        .map(|(index, animation)| {
            let mut tracks = Vec::new();
            for channel in animation.channels() {
                let reader = channel.reader(data);
                let (Some(times), Some(outputs)) = (reader.read_inputs(), reader.read_outputs())
                else {
                    continue;
                };
                let times: Vec<f32> = times.collect();
                let interpolation = channel.sampler().interpolation();
                // A cubic curve has a slope before and after each value,
                // which is left out.
                let cubic = interpolation == gltf::animation::Interpolation::CubicSpline;
                let (skip, every) = if cubic { (1, 3) } else { (0, 1) };
                use gltf::animation::util::ReadOutputs;
                let values = match outputs {
                    ReadOutputs::Translations(v) => {
                        Values::Translation(v.skip(skip).step_by(every).map(Vec3::from).collect())
                    }
                    ReadOutputs::Rotations(v) => Values::Rotation(
                        v.into_f32()
                            .skip(skip)
                            .step_by(every)
                            .map(|q| Quat::from_array(q).normalize())
                            .collect(),
                    ),
                    ReadOutputs::Scales(v) => {
                        Values::Scale(v.skip(skip).step_by(every).map(Vec3::from).collect())
                    }
                    ReadOutputs::MorphTargetWeights(_) => continue,
                };
                tracks.push(Track {
                    node: channel.target().node().index(),
                    times,
                    values,
                    step: interpolation == gltf::animation::Interpolation::Step,
                });
            }
            let length = tracks
                .iter()
                .filter_map(|t| t.times.last().copied())
                .fold(0.0, f32::max);
            let name = animation
                .name()
                .map_or_else(|| format!("animation {}", index + 1), str::to_string);
            Clip {
                name,
                length,
                tracks,
            }
        })
        .collect();
    Rig {
        bones,
        skins,
        clips,
        sources,
        center: Vec3::ZERO,
        size: Vec3::ONE,
    }
}

fn rgba(data: &gltf::image::Data) -> Option<Image> {
    use gltf::image::Format;
    // Channels of each pixel and bytes of each channel.
    let (channels, bytes) = match data.format {
        Format::R8 => (1, 1),
        Format::R8G8 => (2, 1),
        Format::R8G8B8 => (3, 1),
        Format::R8G8B8A8 => (4, 1),
        Format::R16 => (1, 2),
        Format::R16G16 => (2, 2),
        Format::R16G16B16 => (3, 2),
        Format::R16G16B16A16 => (4, 2),
        _ => return None,
    };
    let pixels = data
        .pixels
        .chunks_exact(channels * bytes)
        .flat_map(|pixel| {
            // The high byte of each channel is enough for the screen.
            let at = |channel: usize| pixel[channel * bytes + bytes - 1];
            match channels {
                1 => [at(0), at(0), at(0), 255],
                2 => [at(0), at(0), at(0), at(1)],
                3 => [at(0), at(1), at(2), 255],
                _ => [at(0), at(1), at(2), at(3)],
            }
        })
        .collect();
    Some(Image {
        width: data.width,
        height: data.height,
        pixels,
    })
}

#[derive(Clone)]
struct Material {
    color: [u8; 3],
    roughness: f32,
    picture: Option<String>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: [204; 3],
            roughness: 0.6,
            picture: None,
        }
    }
}

/// Files named inside a model are only looked for next to it.
fn beside(model: &Path, name: &str) -> Option<std::path::PathBuf> {
    let name = name.rsplit(['/', '\\']).next()?;
    Some(model.parent()?.join(name))
}

fn load_materials(path: &Path) -> HashMap<String, Material> {
    let mut found = HashMap::new();
    let mut current: Option<String> = None;
    for line in fs::read_to_string(path).unwrap_or_default().lines() {
        let line = line.trim();
        let Some((word, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let rest = rest.trim();
        if word == "newmtl" {
            current = Some(rest.to_string());
            found.insert(rest.to_string(), Material::default());
            continue;
        }
        let Some(material) = current.as_ref().and_then(|c| found.get_mut(c)) else {
            continue;
        };
        let numbers: Vec<f32> = rest
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        match (word, numbers.as_slice()) {
            ("Kd", [r, g, b, ..]) => {
                material.color = [r, g, b].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            ("Ns", [shine, ..]) => material.roughness = (1.0 - shine / 1000.0).clamp(0.1, 1.0),
            ("map_Kd", _) => material.picture = rest.split_whitespace().last().map(str::to_string),
            _ => {}
        }
    }
    found
}

fn load_obj(path: &Path) -> Result<Vec<Part>, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (mut positions, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
    let mut materials = HashMap::new();
    // One part for each material, in the order they appear.
    let mut names: Vec<String> = vec![String::new()];
    let mut parts: Vec<(Vec<Vertex>, Vec<u32>, bool)> = vec![Default::default()];
    let mut part = 0;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(word) = words.next() else {
            continue;
        };
        let numbers = || {
            let mut values = [0.0_f32; 3];
            for (value, text) in values.iter_mut().zip(words.clone()) {
                *value = text.parse().unwrap_or(0.0);
            }
            values
        };
        match word {
            // OBJ has z towards the viewer; here it goes away.
            "v" => positions.push({
                let [x, y, z] = numbers();
                [x, y, -z]
            }),
            "vn" => normals.push({
                let [x, y, z] = numbers();
                [x, y, -z]
            }),
            "vt" => uvs.push({
                let [u, v, _] = numbers();
                [u, 1.0 - v]
            }),
            "mtllib" => {
                if let Some(file) = words.next().and_then(|n| beside(path, n)) {
                    materials.extend(load_materials(&file));
                }
            }
            "usemtl" => {
                let name = words.next().unwrap_or_default().to_string();
                part = names.iter().position(|n| *n == name).unwrap_or_else(|| {
                    names.push(name);
                    parts.push(Default::default());
                    names.len() - 1
                });
            }
            "f" => {
                let (vertices, indices, flat) = &mut parts[part];
                let first = vertices.len() as u32;
                for corner in words {
                    let mut numbers = corner.split('/');
                    // Numbers start at 1; negative ones count from the end.
                    let mut pick = |length: usize| {
                        let n: i64 = numbers.next()?.parse().ok()?;
                        let index = if n < 0 { length as i64 + n } else { n - 1 };
                        usize::try_from(index).ok().filter(|i| *i < length)
                    };
                    let position = pick(positions.len()).ok_or("a face uses a missing point")?;
                    let uv = pick(uvs.len()).map_or([0.0; 2], |i| uvs[i]);
                    let normal = pick(normals.len()).map(|i| normals[i]);
                    *flat |= normal.is_none();
                    vertices.push(Vertex {
                        position: positions[position],
                        normal: normal.unwrap_or_default(),
                        uv,
                    });
                }
                for next in first + 2..vertices.len() as u32 {
                    indices.extend([first, next - 1, next]);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (name, (mut vertices, indices, flat)) in names.into_iter().zip(parts) {
        if flat {
            smooth_normals(&mut vertices, &indices);
        }
        let material = materials.get(&name).cloned().unwrap_or_default();
        let image = material
            .picture
            .and_then(|p| beside(path, &p))
            .and_then(|p| image::open(p).ok())
            .map(|i| {
                let pixels = i.to_rgba8();
                Image {
                    width: pixels.width(),
                    height: pixels.height(),
                    pixels: pixels.into_raw(),
                }
            });
        out.push(Part {
            vertices,
            indices,
            color: material.color,
            metallic: 0.0,
            roughness: material.roughness,
            image,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("spark-model-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes a binary glTF from its description and data.
    fn glb(path: &Path, json: &str, binary: &[u8]) {
        let mut json = json.as_bytes().to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut file = b"glTF".to_vec();
        let word = |file: &mut Vec<u8>, n: usize| file.extend((n as u32).to_le_bytes());
        word(&mut file, 2);
        word(&mut file, 28 + json.len() + binary.len());
        word(&mut file, json.len());
        file.extend(b"JSON");
        file.extend(&json);
        word(&mut file, binary.len());
        file.extend(b"BIN\0");
        file.extend(binary);
        fs::write(path, file).unwrap();
    }

    #[test]
    fn a_bone_moves_the_vertices_of_its_skin() {
        let dir = folder("skin");
        let path = dir.join("a.glb");
        let mut binary = Vec::new();
        let floats = |binary: &mut Vec<u8>, values: &[f32]| {
            binary.extend(values.iter().flat_map(|v| v.to_le_bytes()));
        };
        // A triangle whose last corner follows the second bone.
        floats(&mut binary, &[0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0]);
        binary.extend([0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
        floats(
            &mut binary,
            &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        );
        // The second bone slides two units to the right in one second.
        floats(&mut binary, &[0.0, 1.0]);
        floats(&mut binary, &[0.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
        glb(
            &path,
            r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,1,2]}],
"nodes":[{"mesh":0,"skin":0},{},{}],"skins":[{"joints":[1,2]}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}]}],
"animations":[{"name":"slide","channels":[{"sampler":0,"target":{"node":2,"path":"translation"}}],
"samplers":[{"input":3,"output":4}]}],
"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[2,2,0]},
{"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"},
{"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"},
{"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
{"bufferView":4,"componentType":5126,"count":2,"type":"VEC3"}],
"bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":12},
{"buffer":0,"byteOffset":48,"byteLength":48},{"buffer":0,"byteOffset":96,"byteLength":8},
{"buffer":0,"byteOffset":104,"byteLength":24}],"buffers":[{"byteLength":128}]}"#,
            &binary,
        );
        let model = load(&path).unwrap();
        let rig = model.rig.as_ref().unwrap();
        assert_eq!(rig.clip("slide"), Some(0));
        // The weights of the second corner of the data are all on bone 0.
        let rest = model.parts[0].vertices[2].position;
        let halfway = rig.pose(0, 0.5)[0][2].position;
        assert!(
            (halfway[0] - rest[0] - 0.5).abs() < 0.001,
            "{rest:?} {halfway:?}"
        );
        assert_eq!(
            rig.pose(0, 0.5)[0][0].position,
            model.parts[0].vertices[0].position
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_an_obj_with_its_materials() {
        let dir = folder("obj");
        fs::write(dir.join("a.mtl"), "newmtl red\nKd 1 0 0\n").unwrap();
        let path = dir.join("a.obj");
        // A square 4 wide and 2 high.
        fs::write(
            &path,
            "mtllib a.mtl\nv 0 0 0\nv 4 0 0\nv 4 2 0\nv 0 2 0\nusemtl red\nf 1 2 3 -1\n",
        )
        .unwrap();
        let model = load(&path).unwrap();
        assert_eq!(model.parts.len(), 1);
        assert_eq!(model.parts[0].color, [255, 0, 0]);
        assert_eq!(model.parts[0].indices.len(), 6);
        assert_eq!(model.size[0], 4.0);
        assert_eq!(model.starting_size()[0..2], [150.0, 75.0]);
        let first = &model.parts[0].vertices[0];
        assert_eq!(first.position, [-0.5, -0.5, 0.0]);
        // It faces the viewer.
        assert_eq!(first.normal, [0.0, 0.0, -1.0]);
        fs::write(&path, "v 0 0 0\nf 1 2 3\n").unwrap();
        assert!(load(&path).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_a_binary_gltf() {
        let dir = folder("glb");
        let path = dir.join("a.glb");
        let points: [f32; 9] = [0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0];
        let binary: Vec<u8> = points.iter().flat_map(|p| p.to_le_bytes()).collect();
        let mut json = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
"nodes":[{"mesh":0,"translation":[5,0,0]}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[2,2,0]}],
"bufferViews":[{"buffer":0,"byteLength":36}],"buffers":[{"byteLength":36}]}"#
            .as_bytes()
            .to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 12 + 8 + json.len() + 8 + binary.len();
        let mut file = b"glTF".to_vec();
        let word = |file: &mut Vec<u8>, n: usize| file.extend((n as u32).to_le_bytes());
        word(&mut file, 2);
        word(&mut file, total);
        word(&mut file, json.len());
        file.extend(b"JSON");
        file.extend(&json);
        word(&mut file, binary.len());
        file.extend(b"BIN\0");
        file.extend(&binary);
        fs::write(&path, file).unwrap();
        let model = load(&path).unwrap();
        assert_eq!(model.size[0..2], [2.0, 2.0]);
        assert_eq!(model.parts[0].vertices[1].position[0], 0.5);
        assert_eq!(model.parts[0].vertices[0].normal, [0.0, 0.0, -1.0]);
        fs::remove_dir_all(dir).unwrap();
    }
}
