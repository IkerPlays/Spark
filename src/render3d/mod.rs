//! Draws 3D scenes on the GPU, inside a rectangle of the interface: a shadow
//! pass from the sun, then the sky and the objects into a smoothed picture that
//! is copied onto the screen.

mod mesh;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::{rig::Rig, scene::Environment};
use eframe::{
    egui,
    egui_wgpu::{self, wgpu},
};
use glam::{
    camera::lh::{proj, view},
    Mat4, Vec3, Vec4,
};
use wgpu::util::DeviceExt;

/// Screen height over the distance at which one unit covers one point: about 50
/// degrees from top to bottom.
pub const FOCAL: f32 = 1.07;

const SHADOW_SIZE: u32 = 2048;
const SAMPLES: u32 = 4;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Larger pictures are scaled down; every phone can hold this.
const PICTURE_SIZE: u32 = 2048;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Box,
    Sphere,
    Cylinder,
    Cone,
    Torus,
    /// The triangles of [`Object::model`].
    Model,
}

/// In the order of [`Form`].
fn meshes() -> [mesh::Mesh; 5] {
    [
        mesh::cube(),
        mesh::sphere(),
        mesh::cylinder(),
        mesh::cone(),
        mesh::torus(),
    ]
}

/// Point lights beyond this many are left out.
const LIGHTS: usize = 16;

/// A light shining in every direction, in scene space.
pub struct Light {
    pub position: [f32; 3],
    pub color: [u8; 3],
    pub energy: f32,
    pub range: f32,
}

/// Part of an image file that covers an object.
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub path: PathBuf,
    pub frame: u32,
    pub frames: u32,
}

/// One object, in scene space: y grows downwards and z away from the viewer.
pub struct Object {
    pub form: Form,
    pub center: [f32; 3],
    pub size: [f32; 3],
    /// Degrees around the vertical axis.
    pub yaw: f32,
    pub color: [u8; 3],
    pub picture: Option<Picture>,
    pub metallic: f32,
    pub roughness: f32,
    pub emission: f32,
    /// The file of a [`Form::Model`].
    pub model: Option<PathBuf>,
    /// The animation it is playing.
    pub clip: String,
}

/// Everything one picture needs, in scene space.
pub struct Frame {
    /// Where it goes, in points.
    pub rect: egui::Rect,
    pub eye: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    /// What the camera looks at, and where shadows are sharpest.
    pub target: [f32; 3],
    /// Screen height over the distance at which a unit covers one point.
    pub focal: f32,
    pub environment: Environment,
    pub lights: Vec<Light>,
    /// Seconds into the animations of the models.
    pub time: f32,
    pub objects: Vec<Object>,
}

fn world(point: [f32; 3]) -> Vec3 {
    Vec3::new(point[0], -point[1], point[2])
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_projection: [[f32; 4]; 4],
    light_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    sun: [f32; 4],
    view: [f32; 4],
    sun_color: [f32; 4],
    zenith: [f32; 4],
    horizon: [f32; 4],
    ground: [f32; 4],
    lights: [[[f32; 4]; 2]; LIGHTS],
}

/// A colour of the interface as an amount of light.
fn radiance(color: [u8; 3], strength: f32) -> Vec3 {
    Vec3::from(color.map(|c| (f32::from(c) / 255.0).powf(2.2))) * strength
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    model: [[f32; 4]; 4],
    color: [f32; 4],
    frame: [f32; 4],
    material: [f32; 4],
}

fn model(object: &Object) -> Mat4 {
    Mat4::from_translation(world(object.center))
        * Mat4::from_rotation_y(-object.yaw.to_radians())
        * Mat4::from_scale(Vec3::from(object.size))
}

fn globals(frame: &Frame) -> Globals {
    let (eye, target) = (world(frame.eye), world(frame.target));
    let (right, up, forward) = (world(frame.right), world(frame.up), world(frame.forward));
    let from_world = Mat4::from_cols(
        Vec4::new(right.x, up.x, forward.x, 0.0),
        Vec4::new(right.y, up.y, forward.y, 0.0),
        Vec4::new(right.z, up.z, forward.z, 0.0),
        Vec4::new(-right.dot(eye), -up.dot(eye), -forward.dot(eye), 1.0),
    );
    let aspect = frame.rect.width() / frame.rect.height().max(1.0);
    let tangent = 0.5 / frame.focal.max(0.1);
    let distance = eye.distance(target);
    let projection = proj::directx::perspective(2.0 * tangent.atan(), aspect, 5.0, 20_000.0);

    let environment = &frame.environment;
    let (around_sin, around_cos) = environment.sun_angle.to_radians().sin_cos();
    let (height_sin, height_cos) = environment.sun_height.to_radians().sin_cos();
    let sun = Vec3::new(around_sin * height_cos, height_sin, around_cos * height_cos);
    // The shadow map covers more as the camera steps back.
    let reach = (distance * 0.9).clamp(500.0, 2500.0);
    let light_view = view::look_at_mat4(target + sun * 3000.0, target, Vec3::Y);
    let light = proj::directx::orthographic(-reach, reach, -reach, reach, 1.0, 6000.0) * light_view;

    let vector = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
    Globals {
        view_projection: (projection * from_world).to_cols_array_2d(),
        light_projection: light.to_cols_array_2d(),
        eye: vector(eye, 1.0),
        right: vector(right, 0.0),
        up: vector(up, 0.0),
        forward: vector(forward, 0.0),
        sun: vector(sun, 1.0 / SHADOW_SIZE as f32),
        view: [tangent, aspect, distance + 900.0, 0.00035 * environment.fog],
        sun_color: vector(
            radiance(environment.sun_color, 1.55 * environment.sun_energy),
            0.0,
        ),
        zenith: vector(radiance(environment.sky, 1.0), environment.ambient),
        horizon: vector(radiance(environment.horizon, 1.0), 0.0),
        ground: vector(
            radiance(environment.ground, 1.0),
            frame.lights.len().min(LIGHTS) as f32,
        ),
        lights: std::array::from_fn(|i| {
            frame.lights.get(i).map_or([[0.0; 4]; 2], |l| {
                [
                    vector(world(l.position), l.range.max(1.0)),
                    vector(radiance(l.color, 2.5 * l.energy), 0.0),
                ]
            })
        }),
    }
}

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum MeshKey {
    Form(u8),
    /// One part of a model file.
    Part(PathBuf, usize),
    /// The same, in the pose of one of its animations.
    Posed(PathBuf, usize, usize),
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum PictureKey {
    None,
    File(PathBuf),
    Part(PathBuf, usize),
}

/// Instances of one mesh with one picture, drawn in a single call.
struct Batch {
    mesh: MeshKey,
    picture: PictureKey,
    range: std::ops::Range<u32>,
}

/// What a part of a model adds to the objects that show it.
#[derive(Clone, Copy)]
struct Look {
    color: [u8; 3],
    metallic: f32,
    roughness: f32,
    textured: bool,
}

/// Groups the objects into as few draws as possible. `parts` tells the looks of
/// the parts of a model, or nothing if it could not be read.
fn batches<'a>(
    objects: &[Object],
    parts: impl Fn(&Path) -> &'a [Look],
    clip_of: impl Fn(&Path, &str) -> Option<usize>,
) -> (Vec<Instance>, Vec<Batch>) {
    let mut pieces: Vec<(MeshKey, PictureKey, Instance)> = Vec::new();
    for object in objects {
        let [r, g, b] = object.color.map(|c| f32::from(c) / 255.0);
        let model = model(object).to_cols_array_2d();
        match (&object.form, &object.model) {
            (Form::Model, Some(path)) => {
                for (index, look) in parts(path).iter().enumerate() {
                    let [pr, pg, pb] = look.color.map(|c| f32::from(c) / 255.0);
                    pieces.push((
                        match clip_of(path, &object.clip) {
                            Some(clip) => MeshKey::Posed(path.clone(), clip, index),
                            None => MeshKey::Part(path.clone(), index),
                        },
                        if look.textured {
                            PictureKey::Part(path.clone(), index)
                        } else {
                            PictureKey::None
                        },
                        Instance {
                            model,
                            // The colour of the node tints the whole model.
                            color: [r * pr, g * pg, b * pb, 1.0],
                            frame: [0.0, 1.0, f32::from(u8::from(look.textured)), 0.0],
                            material: [look.metallic, look.roughness, object.emission, 0.0],
                        },
                    ));
                }
            }
            (Form::Model, None) => {}
            _ => {
                let frame = object.picture.as_ref().map_or([0.0, 1.0, 0.0, 0.0], |p| {
                    let width = 1.0 / p.frames.max(1) as f32;
                    [p.frame as f32 * width, width, 1.0, 0.0]
                });
                let picture = object
                    .picture
                    .as_ref()
                    .map_or(PictureKey::None, |p| PictureKey::File(p.path.clone()));
                pieces.push((
                    MeshKey::Form(object.form as u8),
                    picture,
                    Instance {
                        model,
                        color: [r, g, b, 1.0],
                        frame,
                        material: [object.metallic, object.roughness, object.emission, 0.0],
                    },
                ));
            }
        }
    }
    pieces.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    let mut instances = Vec::with_capacity(pieces.len());
    let mut batches: Vec<Batch> = Vec::new();
    for (mesh, picture, instance) in pieces {
        let at = instances.len() as u32;
        instances.push(instance);
        match batches.last_mut() {
            Some(last) if last.mesh == mesh && last.picture == picture => {
                last.range.end = at + 1;
            }
            _ => batches.push(Batch {
                mesh,
                picture,
                range: at..at + 1,
            }),
        }
    }
    (instances, batches)
}

/// A model file on the graphics card.
#[derive(Default)]
struct Loaded {
    looks: Vec<Look>,
    shapes: Vec<Shape>,
    pictures: Vec<Option<wgpu::BindGroup>>,
    rig: Option<Rig>,
    /// The parts posed for each animation in use.
    posed: HashMap<usize, Vec<Shape>>,
}

struct Shape {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

impl Shape {
    fn new(device: &wgpu::Device, mesh: &mesh::Mesh) -> Self {
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("spark_shape"),
                contents,
                usage,
            })
        };
        Self {
            vertices: buffer(
                bytemuck::cast_slice(&mesh.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                bytemuck::cast_slice(&mesh.indices),
                wgpu::BufferUsages::INDEX,
            ),
            count: mesh.indices.len() as u32,
        }
    }
}

/// The textures a picture of one size is drawn into.
struct Targets {
    size: [u32; 2],
    color: wgpu::TextureView,
    resolved: wgpu::TextureView,
    depth: wgpu::TextureView,
    blit: wgpu::BindGroup,
    /// Two small pictures the halo is blurred between.
    halo: [(wgpu::TextureView, wgpu::BindGroup); 2],
}

struct Renderer {
    object_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    blit_pipeline: wgpu::RenderPipeline,
    /// Picks what shines, then blurs it across and down.
    halo_pipelines: [wgpu::RenderPipeline; 3],
    strength: wgpu::Buffer,
    strength_group: wgpu::BindGroup,
    globals: wgpu::Buffer,
    globals_group: wgpu::BindGroup,
    shadow_map: wgpu::TextureView,
    shadow_group: wgpu::BindGroup,
    picture_layout: wgpu::BindGroupLayout,
    blit_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// For the pictures of models, which may repeat across a surface.
    tiled: wgpu::Sampler,
    blank: wgpu::BindGroup,
    pictures: HashMap<PathBuf, (Option<SystemTime>, Option<wgpu::BindGroup>)>,
    models: HashMap<PathBuf, (Option<SystemTime>, Loaded)>,
    shapes: [Shape; 5],
    instances: wgpu::Buffer,
    capacity: usize,
    batches: Vec<Batch>,
    targets: Option<Targets>,
}

fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32, kind: wgpu::SamplerBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(kind),
        count: None,
    }
}

fn pair(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("spark_texture"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn texture(
    device: &wgpu::Device,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    samples: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("spark_target"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pixels: &[u8],
    size: [u32; 2],
) -> wgpu::TextureView {
    let target = texture(
        device,
        size,
        COLOR,
        1,
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    );
    queue.write_texture(
        target.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * 4),
            rows_per_image: Some(size[1]),
        },
        target.size(),
    );
    target.create_view(&Default::default())
}

fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("spark_instances"),
        size: (capacity * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Renderer {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, screen: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let blit = device.create_shader_module(wgpu::include_wgsl!("blit.wgsl"));
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("spark_layout"),
                entries,
            })
        };
        let globals_layout = layout(&[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }]);
        let shadow_layout = layout(&[
            texture_entry(0, wgpu::TextureSampleType::Depth),
            sampler_entry(1, wgpu::SamplerBindingType::Comparison),
        ]);
        let filtered = wgpu::TextureSampleType::Float { filterable: true };
        let picture_layout = layout(&[
            texture_entry(0, filtered),
            sampler_entry(1, wgpu::SamplerBindingType::Filtering),
        ]);
        let blit_layout = layout(&[
            texture_entry(0, filtered),
            sampler_entry(1, wgpu::SamplerBindingType::Filtering),
        ]);

        let pipeline_layout = |groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("spark_pipeline_layout"),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let full_layout = pipeline_layout(&[
            Some(&globals_layout),
            Some(&shadow_layout),
            Some(&picture_layout),
        ]);
        let shadow_pass_layout = pipeline_layout(&[Some(&globals_layout)]);
        let strength_layout = layout(&[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }]);
        let blit_pass_layout = pipeline_layout(&[
            Some(&blit_layout),
            Some(&blit_layout),
            Some(&strength_layout),
        ]);
        let halo_pass_layout = pipeline_layout(&[Some(&blit_layout)]);

        let vertex_attributes =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
        let instance_attributes = wgpu::vertex_attr_array![
            3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4,
            7 => Float32x4, 8 => Float32x4, 9 => Float32x4
        ];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<mesh::Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &vertex_attributes,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &instance_attributes,
            }),
        ];
        let depth_state = |write, compare, bias| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: wgpu::StencilState::default(),
            bias,
        };
        let smooth = wgpu::MultisampleState {
            count: SAMPLES,
            ..Default::default()
        };
        let pipeline = |module: &wgpu::ShaderModule,
                        layout: &wgpu::PipelineLayout,
                        vertex: &str,
                        fragment: Option<(&str, wgpu::TextureFormat)>,
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                        depth: Option<wgpu::DepthStencilState>,
                        multisample: wgpu::MultisampleState| {
            let targets = [fragment.map(|(_, format)| wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("spark_pipeline"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vertex),
                    buffers,
                    compilation_options: Default::default(),
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: depth,
                multisample,
                fragment: fragment.map(|(entry, _)| wgpu::FragmentState {
                    module,
                    entry_point: Some(entry),
                    targets: &targets,
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let object_pipeline = pipeline(
            &shader,
            &full_layout,
            "object_vertex",
            Some(("object_fragment", COLOR)),
            &buffers,
            Some(depth_state(
                true,
                wgpu::CompareFunction::LessEqual,
                Default::default(),
            )),
            smooth,
        );
        let sky_pipeline = pipeline(
            &shader,
            &full_layout,
            "screen_vertex",
            Some(("sky_fragment", COLOR)),
            &[],
            Some(depth_state(
                false,
                wgpu::CompareFunction::Always,
                Default::default(),
            )),
            smooth,
        );
        let shadow_pipeline = pipeline(
            &shader,
            &shadow_pass_layout,
            "shadow_vertex",
            None,
            &buffers,
            Some(depth_state(
                true,
                wgpu::CompareFunction::LessEqual,
                wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            )),
            Default::default(),
        );
        let blit_entry = if screen.is_srgb() {
            "decoded"
        } else {
            "encoded"
        };
        let blit_pipeline = pipeline(
            &blit,
            &blit_pass_layout,
            "vertex",
            Some((blit_entry, screen)),
            &[],
            None,
            Default::default(),
        );

        let halo_pipelines = ["bright", "across", "down"].map(|entry| {
            pipeline(
                &blit,
                &halo_pass_layout,
                "vertex",
                Some((entry, COLOR)),
                &[],
                None,
                Default::default(),
            )
        });
        let strength = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spark_strength"),
            size: size_of::<[f32; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let strength_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spark_strength"),
            layout: &strength_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: strength.as_entire_binding(),
            }],
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spark_globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spark_globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        let shadow_map = texture(
            device,
            [SHADOW_SIZE; 2],
            DEPTH,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let comparison = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("spark_shadow_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow_group = pair(device, &shadow_layout, &shadow_map, &comparison);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("spark_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let tiled = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("spark_tiled_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let white = upload(device, queue, &[255; 4], [1, 1]);
        let blank = pair(device, &picture_layout, &white, &sampler);

        Self {
            object_pipeline,
            shadow_pipeline,
            sky_pipeline,
            blit_pipeline,
            halo_pipelines,
            strength,
            strength_group,
            globals,
            globals_group,
            shadow_map,
            shadow_group,
            picture_layout,
            blit_layout,
            sampler,
            tiled,
            blank,
            pictures: HashMap::new(),
            models: HashMap::new(),
            shapes: meshes().map(|mesh| Shape::new(device, &mesh)),
            instances: instance_buffer(device, 64),
            capacity: 64,
            batches: Vec::new(),
            targets: None,
        }
    }

    /// Loads a picture, or loads it again if the file changed.
    fn load_picture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, path: &Path) {
        let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if self.pictures.get(path).is_some_and(|p| p.0 == changed) {
            return;
        }
        // A file that is not an image leaves the object with its own colour.
        let group = image::ImageReader::open(path)
            .ok()
            .and_then(|r| r.with_guessed_format().ok())
            .and_then(|r| r.decode().ok())
            .map(|mut image| {
                if image.width().max(image.height()) > PICTURE_SIZE {
                    image = image.thumbnail(PICTURE_SIZE, PICTURE_SIZE);
                }
                let pixels = image.to_rgba8();
                let size = [pixels.width(), pixels.height()];
                let view = upload(device, queue, &pixels, size);
                pair(device, &self.picture_layout, &view, &self.sampler)
            });
        self.pictures.insert(path.to_path_buf(), (changed, group));
    }

    fn load_model(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, path: &Path) {
        let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if self.models.get(path).is_some_and(|m| m.0 == changed) {
            return;
        }
        // A model that cannot be read is simply not drawn; the inspector says
        // why when it is chosen.
        let mut loaded = Loaded::default();
        let (parts, rig) =
            crate::model::load(path).map_or_else(|_| (Vec::new(), None), |m| (m.parts, m.rig));
        loaded.rig = rig;
        for part in parts {
            let picture = part.image.filter(|i| i.width > 0 && i.height > 0).map(|i| {
                let mut size = [i.width, i.height];
                let mut pixels = i.pixels;
                if size[0].max(size[1]) > PICTURE_SIZE {
                    if let Some(full) = image::RgbaImage::from_raw(size[0], size[1], pixels) {
                        let small = image::DynamicImage::ImageRgba8(full)
                            .thumbnail(PICTURE_SIZE, PICTURE_SIZE)
                            .to_rgba8();
                        size = [small.width(), small.height()];
                        pixels = small.into_raw();
                    } else {
                        size = [1, 1];
                        pixels = vec![255; 4];
                    }
                }
                let view = upload(device, queue, &pixels, size);
                pair(device, &self.picture_layout, &view, &self.tiled)
            });
            loaded.looks.push(Look {
                color: part.color,
                metallic: part.metallic,
                roughness: part.roughness,
                textured: picture.is_some(),
            });
            loaded.pictures.push(picture);
            loaded.shapes.push(Shape::new(
                device,
                &mesh::Mesh {
                    vertices: part.vertices,
                    indices: part.indices,
                },
            ));
        }
        self.models.insert(path.to_path_buf(), (changed, loaded));
    }

    /// Writes the vertices of an animated model as they are `time` seconds in.
    fn pose(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        path: &Path,
        clip: usize,
        time: f32,
    ) {
        let Some((_, loaded)) = self.models.get_mut(path) else {
            return;
        };
        let Some(rig) = &loaded.rig else {
            return;
        };
        let parts = rig.pose(clip, time);
        let shapes = loaded.posed.entry(clip).or_insert_with(|| {
            parts
                .iter()
                .zip(&loaded.shapes)
                .map(|(vertices, rest)| Shape {
                    vertices: device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("spark_posed"),
                        size: size_of_val(vertices.as_slice()) as u64,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }),
                    indices: rest.indices.clone(),
                    count: rest.count,
                })
                .collect()
        });
        for (shape, vertices) in shapes.iter().zip(&parts) {
            queue.write_buffer(&shape.vertices, 0, bytemuck::cast_slice(vertices));
        }
    }

    fn resize(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let view = |format, samples, usage| {
            texture(device, size, format, samples, usage).create_view(&Default::default())
        };
        let resolved = view(COLOR, 1, attachment | wgpu::TextureUsages::TEXTURE_BINDING);
        let blit = pair(device, &self.blit_layout, &resolved, &self.sampler);
        self.targets = Some(Targets {
            size,
            color: view(COLOR, SAMPLES, attachment),
            depth: view(DEPTH, SAMPLES, attachment),
            resolved,
            blit,
            halo: std::array::from_fn(|_| {
                let small = [(size[0] / 4).max(1), (size[1] / 4).max(1)];
                let view = texture(
                    device,
                    small,
                    COLOR,
                    1,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING,
                )
                .create_view(&Default::default());
                let group = pair(device, &self.blit_layout, &view, &self.sampler);
                (view, group)
            }),
        });
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pictures: bool) {
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for batch in &self.batches {
            let shape = match &batch.mesh {
                MeshKey::Form(form) => self.shapes.get(*form as usize),
                MeshKey::Part(path, part) => {
                    self.models.get(path).and_then(|m| m.1.shapes.get(*part))
                }
                MeshKey::Posed(path, clip, part) => self
                    .models
                    .get(path)
                    .and_then(|m| m.1.posed.get(clip)?.get(*part)),
            };
            let Some(shape) = shape else {
                continue;
            };
            if pictures {
                let group = match &batch.picture {
                    PictureKey::None => None,
                    PictureKey::File(path) => self.pictures.get(path).and_then(|p| p.1.as_ref()),
                    PictureKey::Part(path, part) => self
                        .models
                        .get(path)
                        .and_then(|m| m.1.pictures.get(*part)?.as_ref()),
                };
                pass.set_bind_group(2, group.unwrap_or(&self.blank), &[]);
            }
            pass.set_vertex_buffer(0, shape.vertices.slice(..));
            pass.set_index_buffer(shape.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..shape.count, 0, batch.range.clone());
        }
    }

    fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame,
        size: [u32; 2],
    ) {
        for object in &frame.objects {
            if let Some(picture) = &object.picture {
                self.load_picture(device, queue, &picture.path);
            }
            if let Some(model) = &object.model {
                self.load_model(device, queue, model);
            }
        }
        let models = &self.models;
        let (mut instances, batches) = batches(
            &frame.objects,
            |path| models.get(path).map_or(&[], |m| &m.1.looks),
            |path, clip| models.get(path)?.1.rig.as_ref()?.clip(clip),
        );
        // Each animation in use is posed once, however many objects show it.
        let mut posed = Vec::new();
        for batch in &batches {
            if let MeshKey::Posed(path, clip, _) = &batch.mesh {
                if !posed.contains(&(path, *clip)) {
                    posed.push((path, *clip));
                }
            }
        }
        for (path, clip) in posed {
            self.pose(device, queue, path, clip, frame.time);
        }
        // Without its image an object keeps its colour.
        for batch in &batches {
            let missing = match &batch.picture {
                PictureKey::File(p) => self.pictures.get(p).is_none_or(|g| g.1.is_none()),
                _ => false,
            };
            if missing {
                for instance in &mut instances[batch.range.start as usize..batch.range.end as usize]
                {
                    instance.frame[2] = 0.0;
                }
            }
        }
        self.batches = batches;
        if instances.len() > self.capacity {
            self.capacity = instances.len().next_power_of_two();
            self.instances = instance_buffer(device, self.capacity);
        }
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals(frame)));
        self.resize(device, size);
        let Some(targets) = &self.targets else {
            return;
        };
        let depth = |view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        };

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("spark_shadows"),
            color_attachments: &[],
            depth_stencil_attachment: Some(depth(&self.shadow_map)),
            ..Default::default()
        });
        pass.set_pipeline(&self.shadow_pipeline);
        pass.set_bind_group(0, &self.globals_group, &[]);
        self.draw(&mut pass, false);
        drop(pass);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("spark_scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color,
                resolve_target: Some(&targets.resolved),
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(depth(&targets.depth)),
            ..Default::default()
        });
        pass.set_pipeline(&self.sky_pipeline);
        pass.set_bind_group(0, &self.globals_group, &[]);
        pass.set_bind_group(1, &self.shadow_group, &[]);
        pass.set_bind_group(2, &self.blank, &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&self.object_pipeline);
        self.draw(&mut pass, true);
        drop(pass);

        let glow = frame.environment.glow.clamp(0.0, 3.0);
        queue.write_buffer(
            &self.strength,
            0,
            bytemuck::bytes_of(&[glow, 0.0, 0.0, 0.0]),
        );
        let [first, second] = &targets.halo;
        // Pick what shines, then blur it twice.
        for (pipeline, from, into) in [
            (0, &targets.blit, &first.0),
            (1, &first.1, &second.0),
            (2, &second.1, &first.0),
            (1, &first.1, &second.0),
            (2, &second.1, &first.0),
        ] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("spark_halo"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: into,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.halo_pipelines[pipeline]);
            pass.set_bind_group(0, from, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

impl egui_wgpu::CallbackTrait for Frame {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(renderer) = resources.get_mut::<Renderer>() {
            let limit = device.limits().max_texture_dimension_2d;
            let pixels =
                |length: f32| ((length * screen.pixels_per_point).round() as u32).clamp(1, limit);
            let size = [pixels(self.rect.width()), pixels(self.rect.height())];
            renderer.render(device, queue, encoder, self, size);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(renderer) = resources.get::<Renderer>() else {
            return;
        };
        if let Some(targets) = &renderer.targets {
            pass.set_pipeline(&renderer.blit_pipeline);
            pass.set_bind_group(0, &targets.blit, &[]);
            pass.set_bind_group(1, &targets.halo[0].1, &[]);
            pass.set_bind_group(2, &renderer.strength_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// Prepares the renderer. Call it once, when the window is created.
pub fn install(cc: &eframe::CreationContext<'_>) {
    let Some(state) = &cc.wgpu_render_state else {
        return;
    };
    let renderer = Renderer::new(&state.device, &state.queue, state.target_format);
    state.renderer.write().callback_resources.insert(renderer);
}

/// The shape to add to the painter so that `frame` is drawn in its rectangle.
/// There is room for one 3D picture on screen at a time.
pub fn shape(frame: Frame) -> egui::Shape {
    egui::Shape::Callback(egui_wgpu::Callback::new_paint_callback(frame.rect, frame))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> Frame {
        Frame {
            rect: egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)),
            eye: [0.0, 0.0, -900.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, -1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            target: [0.0; 3],
            focal: FOCAL,
            environment: Environment::default(),
            lights: Vec::new(),
            time: 0.0,
            objects: Vec::new(),
        }
    }

    #[test]
    fn the_projection_matches_the_one_of_the_editor() {
        let projection = Mat4::from_cols_array_2d(&globals(&frame()).view_projection);
        // A point 100 to the right and 50 up, at the distance of the target.
        let clip = projection * world([100.0, -50.0, 0.0]).extend(1.0);
        let (x, y) = (clip.x / clip.w * 400.0, clip.y / clip.w * 300.0);
        let scale = 600.0 * FOCAL / 900.0;
        assert!((x - 100.0 * scale).abs() < 0.01, "{x}");
        assert!((y - 50.0 * scale).abs() < 0.01, "{y}");
        assert!(clip.z > 0.0 && clip.z < clip.w);
    }

    #[test]
    fn objects_are_grouped_by_shape_and_picture() {
        let object = |form, picture: Option<&str>| Object {
            form,
            center: [0.0; 3],
            size: [1.0; 3],
            yaw: 0.0,
            color: [255; 3],
            picture: picture.map(|p| Picture {
                path: p.into(),
                frame: 1,
                frames: 4,
            }),
            metallic: 0.0,
            roughness: 0.5,
            emission: 0.0,
            model: None,
            clip: String::new(),
        };
        let objects = [
            object(Form::Box, None),
            object(Form::Sphere, None),
            object(Form::Box, Some("a.png")),
            object(Form::Box, None),
        ];
        let (instances, batches) = batches(&objects, |_| &[], |_, _| None);
        assert_eq!(instances.len(), 4);
        assert_eq!(batches.len(), 3);
        assert_eq!(batches[0].range, 0..2);
        assert_eq!(instances[2].frame, [0.25, 0.25, 1.0, 0.0]);
    }
}
