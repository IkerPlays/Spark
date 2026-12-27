// The 3D renderer of Spark. World space is x right, y up and z away.

struct Globals {
    view_projection: mat4x4<f32>,
    light_projection: mat4x4<f32>,
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // Towards the sun; w is the size of a shadow map texel.
    sun: vec4<f32>,
    // x: tangent of half the view angle, y: width over height, z: fog start,
    // w: fog density.
    view: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;
@group(2) @binding(0) var picture: texture_2d<f32>;
@group(2) @binding(1) var picture_sampler: sampler;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // One per object: the columns of its transform, its colour, and the first
    // column of the picture, the width of a frame and whether there is one.
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) color: vec4<f32>,
    @location(8) frame: vec4<f32>,
};

struct Surface {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) textured: f32,
};

fn place(v: Vertex) -> vec4<f32> {
    return mat4x4<f32>(v.m0, v.m1, v.m2, v.m3) * vec4<f32>(v.position, 1.0);
}

@vertex
fn shadow_vertex(v: Vertex) -> @builtin(position) vec4<f32> {
    return globals.light_projection * place(v);
}

@vertex
fn object_vertex(v: Vertex) -> Surface {
    var out: Surface;
    let world = place(v);
    out.clip = globals.view_projection * world;
    out.world = world.xyz;
    // Dividing by the squared scale keeps normals right on stretched objects.
    out.normal = v.m0.xyz * (v.normal.x / max(dot(v.m0.xyz, v.m0.xyz), 0.0001))
        + v.m1.xyz * (v.normal.y / max(dot(v.m1.xyz, v.m1.xyz), 0.0001))
        + v.m2.xyz * (v.normal.z / max(dot(v.m2.xyz, v.m2.xyz), 0.0001));
    out.uv = vec2<f32>(v.frame.x + v.uv.x * v.frame.y, v.uv.y);
    out.color = v.color;
    out.textured = v.frame.z;
    return out;
}

fn linear(color: vec3<f32>) -> vec3<f32> {
    return pow(color, vec3<f32>(2.2));
}

// Compresses bright values and encodes for the screen.
fn finish(light: vec3<f32>) -> vec4<f32> {
    let color = light * 0.72;
    let mapped = (color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14);
    return vec4<f32>(pow(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)), 1.0);
}

fn sky(ray: vec3<f32>) -> vec3<f32> {
    let height = ray.y;
    let horizon = vec3<f32>(0.23, 0.29, 0.42);
    let zenith = vec3<f32>(0.022, 0.045, 0.13);
    let ground = vec3<f32>(0.045, 0.043, 0.055);
    var color = mix(horizon, zenith, pow(clamp(height, 0.0, 1.0), 0.55));
    color = mix(color, ground, smoothstep(0.0, -0.18, height));
    let towards_sun = max(dot(ray, globals.sun.xyz), 0.0);
    color += vec3<f32>(1.0, 0.72, 0.42) * (pow(towards_sun, 600.0) * 4.0 + pow(towards_sun, 8.0) * 0.12);
    return color;
}

fn sunlight(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    // Looking a little off the surface avoids it shadowing itself.
    let at = globals.light_projection * vec4<f32>(world + normal * 2.5, 1.0);
    let uv = vec2<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5);
    let texel = globals.sun.w;
    var lit = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let offset = vec2<f32>(f32(x), f32(y)) * texel;
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + offset, at.z - 0.0015);
        }
    }
    lit /= 9.0;
    // Outside the map everything is in the sun.
    let outside = any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || at.z > 1.0;
    return select(lit, 1.0, outside);
}

@fragment
fn object_fragment(in: Surface) -> @location(0) vec4<f32> {
    let texel = textureSample(picture, picture_sampler, in.uv);
    var albedo = linear(in.color.rgb);
    if in.textured > 0.5 {
        if texel.a < 0.5 {
            discard;
        }
        albedo = linear(texel.rgb);
    }
    let normal = normalize(in.normal);
    let to_eye = normalize(globals.eye.xyz - in.world);
    let shade = sunlight(in.world, normal);
    let facing = max(dot(normal, globals.sun.xyz), 0.0);
    // Light from the sky above and bounced off the ground below.
    let around = mix(vec3<f32>(0.09, 0.075, 0.07), vec3<f32>(0.26, 0.33, 0.50), normal.y * 0.5 + 0.5);
    let sun_color = vec3<f32>(1.55, 1.40, 1.20);
    let half_way = normalize(globals.sun.xyz + to_eye);
    let shine = pow(max(dot(normal, half_way), 0.0), 60.0) * 0.35;
    let rim = pow(1.0 - max(dot(normal, to_eye), 0.0), 4.0) * 0.12;
    var color = albedo * (around + sun_color * facing * shade);
    color += sun_color * shine * shade * step(0.001, facing) + vec3<f32>(0.35, 0.45, 0.7) * rim;
    let distance = length(globals.eye.xyz - in.world);
    let haze = 1.0 - exp(-max(distance - globals.view.z, 0.0) * globals.view.w);
    color = mix(color, sky(normalize(vec3<f32>(-to_eye.x, 0.02, -to_eye.z))), haze);
    return finish(color);
}

struct Screen {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
};

// One triangle that covers the whole target.
@vertex
fn screen_vertex(@builtin(vertex_index) index: u32) -> Screen {
    let at = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: Screen;
    out.clip = vec4<f32>(at, 0.0, 1.0);
    out.at = at;
    return out;
}

@fragment
fn sky_fragment(in: Screen) -> @location(0) vec4<f32> {
    let tangent = globals.view.x;
    let ray = globals.forward.xyz
        + globals.right.xyz * in.at.x * tangent * globals.view.y
        + globals.up.xyz * in.at.y * tangent;
    return finish(sky(normalize(ray)));
}
