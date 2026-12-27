// Copies the finished 3D picture into the interface.

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var scene_sampler: sampler;

struct Screen {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Screen {
    let at = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: Screen;
    out.clip = vec4<f32>(at, 0.0, 1.0);
    out.uv = vec2<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5);
    return out;
}

@fragment
fn encoded(in: Screen) -> @location(0) vec4<f32> {
    return textureSample(scene, scene_sampler, in.uv);
}

// For targets that encode on their own.
@fragment
fn decoded(in: Screen) -> @location(0) vec4<f32> {
    let color = textureSample(scene, scene_sampler, in.uv);
    return vec4<f32>(pow(color.rgb, vec3<f32>(2.2)), color.a);
}
