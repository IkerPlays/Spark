//! What makes a glTF model move: its tree of nodes, the bones of its skins and
//! its animations. Poses are computed on the processor, which every platform
//! can do.

use glam::{Mat3, Mat4, Quat, Vec3};

use crate::model::Vertex;

#[derive(Clone, Copy)]
pub struct Bone {
    pub parent: Option<usize>,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

pub struct Skin {
    pub joints: Vec<usize>,
    /// From the space of the mesh to that of each joint.
    pub inverse: Vec<Mat4>,
}

pub enum Values {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

/// How one property of one node changes.
pub struct Track {
    pub node: usize,
    pub times: Vec<f32>,
    pub values: Values,
    /// Jumps from one value to the next instead of blending them.
    pub step: bool,
}

pub struct Clip {
    pub name: String,
    pub length: f32,
    pub tracks: Vec<Track>,
}

/// The vertices of one part as the file has them.
pub struct Source {
    pub node: usize,
    pub skin: Option<usize>,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<[f32; 2]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
}

pub struct Rig {
    pub bones: Vec<Bone>,
    pub skins: Vec<Skin>,
    pub clips: Vec<Clip>,
    pub sources: Vec<Source>,
    /// What the model is moved and scaled by to fill its unit box.
    pub center: Vec3,
    pub size: Vec3,
}

/// glTF has z towards the viewer; here it goes away.
const MIRROR: Vec3 = Vec3::new(1.0, 1.0, -1.0);

impl Track {
    /// The keys around `time` and how far it is between them.
    fn around(&self, time: f32) -> (usize, usize, f32) {
        let next = self.times.partition_point(|t| *t <= time);
        if next == 0 {
            return (0, 0, 0.0);
        }
        if next >= self.times.len() {
            let last = self.times.len() - 1;
            return (last, last, 0.0);
        }
        let (a, b) = (self.times[next - 1], self.times[next]);
        let part = if self.step || b <= a {
            0.0
        } else {
            (time - a) / (b - a)
        };
        (next - 1, next, part)
    }

    fn apply(&self, time: f32, bone: &mut Bone) {
        if self.times.is_empty() {
            return;
        }
        let (a, b, part) = self.around(time);
        match &self.values {
            Values::Translation(v) => {
                if let (Some(x), Some(y)) = (v.get(a), v.get(b)) {
                    bone.translation = x.lerp(*y, part);
                }
            }
            Values::Rotation(v) => {
                if let (Some(x), Some(y)) = (v.get(a), v.get(b)) {
                    bone.rotation = x.slerp(*y, part);
                }
            }
            Values::Scale(v) => {
                if let (Some(x), Some(y)) = (v.get(a), v.get(b)) {
                    bone.scale = x.lerp(*y, part);
                }
            }
        }
    }
}

impl Rig {
    pub fn clip(&self, name: &str) -> Option<usize> {
        self.clips.iter().position(|c| c.name == name)
    }

    /// The transform of every node in the space of the model.
    fn globals(&self, clip: Option<usize>, time: f32) -> Vec<Mat4> {
        let mut bones = self.bones.clone();
        if let Some(clip) = clip.and_then(|c| self.clips.get(c)) {
            let time = if clip.length > 0.0 {
                time.rem_euclid(clip.length)
            } else {
                0.0
            };
            for track in &clip.tracks {
                if let Some(bone) = bones.get_mut(track.node) {
                    track.apply(time, bone);
                }
            }
        }
        let local =
            |b: &Bone| Mat4::from_scale_rotation_translation(b.scale, b.rotation, b.translation);
        (0..bones.len())
            .map(|index| {
                let mut transform = local(&bones[index]);
                let mut parent = bones[index].parent;
                // A file whose nodes loop stops here.
                for _ in 0..64 {
                    let Some(bone) = parent.and_then(|p| bones.get(p)) else {
                        break;
                    };
                    transform = local(bone) * transform;
                    parent = bone.parent;
                }
                transform
            })
            .collect()
    }

    /// The vertices of every part, in the space of the file but mirrored, at
    /// `time` seconds of a clip, or as the file has them without one.
    pub fn raw_pose(&self, clip: Option<usize>, time: f32) -> Vec<Vec<Vertex>> {
        let globals = self.globals(clip, time);
        self.sources
            .iter()
            .map(|source| {
                let own = globals.get(source.node).copied().unwrap_or(Mat4::IDENTITY);
                let skin = source.skin.and_then(|s| self.skins.get(s));
                let joints: Vec<Mat4> = skin.map_or_else(Vec::new, |skin| {
                    skin.joints
                        .iter()
                        .enumerate()
                        .map(|(i, joint)| {
                            let global = globals.get(*joint).copied().unwrap_or(Mat4::IDENTITY);
                            global * skin.inverse.get(i).copied().unwrap_or(Mat4::IDENTITY)
                        })
                        .collect()
                });
                (0..source.positions.len())
                    .map(|v| {
                        let mut transform = own;
                        if let (false, Some(ids), Some(weights)) = (
                            joints.is_empty(),
                            source.joints.get(v),
                            source.weights.get(v),
                        ) {
                            let total: f32 = weights.iter().sum();
                            if total > 1e-4 {
                                transform = Mat4::ZERO;
                                for (id, weight) in ids.iter().zip(weights) {
                                    if let Some(joint) = joints.get(usize::from(*id)) {
                                        transform += *joint * (*weight / total);
                                    }
                                }
                            }
                        }
                        // Good enough for the gentle stretching of characters.
                        let turn = Mat3::from_mat4(transform);
                        let normal = source.normals.get(v).copied().unwrap_or(Vec3::Y);
                        Vertex {
                            position: (transform.transform_point3(source.positions[v]) * MIRROR)
                                .into(),
                            normal: ((turn * normal).normalize_or_zero() * MIRROR).into(),
                            uv: source.uvs.get(v).copied().unwrap_or_default(),
                        }
                    })
                    .collect()
            })
            .collect()
    }

    /// [`Self::raw_pose`] fitted into the unit box of the model.
    pub fn pose(&self, clip: usize, time: f32) -> Vec<Vec<Vertex>> {
        let mut parts = self.raw_pose(Some(clip), time);
        for vertex in parts.iter_mut().flatten() {
            fit_vertex(vertex, self.center, self.size);
        }
        parts
    }
}

pub fn fit_vertex(vertex: &mut Vertex, center: Vec3, size: Vec3) {
    vertex.position = ((Vec3::from(vertex.position) - center) / size).into();
    vertex.normal = (Vec3::from(vertex.normal) * size)
        .normalize_or_zero()
        .into();
}
