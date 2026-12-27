// Adds the glow to the finished 3D picture and copies it into the interface.

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var scene_sampler: sampler;
@group(1) @binding(0) var halo: texture_2d<f32>;
@group(1) @binding(1) var halo_sampler: sampler;

// How strong the halo is: the alpha of the blend colour.
@group(2) @binding(0) var<uniform> strength: vec4<f32>;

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

// Keeps only what shines, at a quarter of the size.
@fragment
fn bright(in: Screen) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(scene));
    var sum = vec3<f32>(0.0);
    for (var x = -1; x <= 1; x += 2) {
        for (var y = -1; y <= 1; y += 2) {
            let color = textureSample(scene, scene_sampler, in.uv + vec2<f32>(f32(x), f32(y)) * texel);
            sum += color.rgb * color.a;
        }
    }
    return vec4<f32>(sum / 4.0, 1.0);
}

fn blurred(uv: vec2<f32>, step: vec2<f32>) -> vec4<f32> {
    var weights = array<f32, 5>(0.227, 0.194, 0.122, 0.054, 0.016);
    var sum = textureSample(scene, scene_sampler, uv).rgb * weights[0];
    for (var i = 1; i < 5; i++) {
        let offset = step * f32(i) * 1.5;
        sum += textureSample(scene, scene_sampler, uv + offset).rgb * weights[i];
        sum += textureSample(scene, scene_sampler, uv - offset).rgb * weights[i];
    }
    return vec4<f32>(sum, 1.0);
}

@fragment
fn across(in: Screen) -> @location(0) vec4<f32> {
    return blurred(in.uv, vec2<f32>(1.0 / f32(textureDimensions(scene).x), 0.0));
}

@fragment
fn down(in: Screen) -> @location(0) vec4<f32> {
    return blurred(in.uv, vec2<f32>(0.0, 1.0 / f32(textureDimensions(scene).y)));
}

fn composed(uv: vec2<f32>) -> vec3<f32> {
    let color = textureSample(scene, scene_sampler, uv).rgb;
    let around = textureSample(halo, halo_sampler, uv).rgb;
    return color + around * strength.x;
}

@fragment
fn encoded(in: Screen) -> @location(0) vec4<f32> {
    return vec4<f32>(composed(in.uv), 1.0);
}

// For targets that encode on their own.
@fragment
fn decoded(in: Screen) -> @location(0) vec4<f32> {
    return vec4<f32>(pow(composed(in.uv), vec3<f32>(2.2)), 1.0);
}
