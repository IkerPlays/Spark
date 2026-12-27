// The 3D renderer of Spark. World space is x right, y up and z away.

struct PointLight {
    // w is how far it reaches.
    position: vec4<f32>,
    color: vec4<f32>,
};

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
    sun_color: vec4<f32>,
    // w is the strength of the light from everywhere.
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    // w is how many point lights there are.
    ground: vec4<f32>,
    lights: array<PointLight, 16>,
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
    // Metallic, roughness and glow.
    @location(9) material: vec4<f32>,
};

struct Surface {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) textured: f32,
    @location(5) material: vec3<f32>,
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
    out.material = v.material.xyz;
    return out;
}

fn linear(color: vec3<f32>) -> vec3<f32> {
    return pow(color, vec3<f32>(2.2));
}

// Compresses bright values and encodes for the screen. Alpha says how much of
// a halo the point gives off.
fn finish(light: vec3<f32>, shining: f32) -> vec4<f32> {
    let color = light * 0.72;
    let mapped = (color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14);
    return vec4<f32>(pow(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)), clamp(shining, 0.0, 1.0));
}

fn sky(ray: vec3<f32>) -> vec3<f32> {
    let height = ray.y;
    var color = mix(globals.horizon.rgb, globals.zenith.rgb, pow(clamp(height, 0.0, 1.0), 0.55));
    color = mix(color, globals.ground.rgb, smoothstep(0.0, -0.18, height));
    let towards_sun = max(dot(ray, globals.sun.xyz), 0.0);
    let glow = pow(towards_sun, 600.0) * 4.0 + pow(towards_sun, 8.0) * 0.12;
    return color + globals.sun_color.rgb * glow * vec3<f32>(0.65, 0.52, 0.35);
}

// Light that reaches a surface from all around: sky above, ground below.
fn around(direction: vec3<f32>) -> vec3<f32> {
    let above = globals.horizon.rgb + globals.zenith.rgb;
    let below = globals.ground.rgb * 1.8;
    return mix(below, above, direction.y * 0.5 + 0.5) * globals.zenith.w;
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

// What a surface sends to the eye of the light arriving from `towards`.
fn reflected(normal: vec3<f32>, to_eye: vec3<f32>, towards: vec3<f32>, diffuse: vec3<f32>, f0: vec3<f32>, roughness: f32) -> vec3<f32> {
    let half_way = normalize(towards + to_eye);
    let facing = max(dot(normal, towards), 0.0);
    let n_h = max(dot(normal, half_way), 0.0);
    let v_h = max(dot(to_eye, half_way), 0.0);
    let a = roughness * roughness;
    let spread = n_h * n_h * (a * a - 1.0) + 1.0;
    // The common factor of pi is left out of both parts.
    let highlight = a * a / max(spread * spread, 0.00001);
    let mirror = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - v_h, 5.0);
    let shine = highlight * mirror * 0.25 / max(v_h * v_h, 0.1);
    return (diffuse + min(shine, vec3<f32>(12.0))) * facing;
}

@fragment
fn object_fragment(in: Surface) -> @location(0) vec4<f32> {
    let texel = textureSample(picture, picture_sampler, in.uv);
    var albedo = linear(in.color.rgb);
    if in.textured > 0.5 {
        if texel.a < 0.5 {
            discard;
        }
        // The colour of the node tints its picture.
        albedo *= linear(texel.rgb);
    }
    let metallic = clamp(in.material.x, 0.0, 1.0);
    let roughness = clamp(in.material.y, 0.08, 1.0);
    let diffuse = albedo * (1.0 - metallic);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let to_eye = normalize(globals.eye.xyz - in.world);
    var normal = normalize(in.normal);
    // The inside of a surface is lit like its outside.
    if dot(normal, to_eye) < -0.2 {
        normal = -normal;
    }

    let shade = sunlight(in.world, normal);
    var color = reflected(normal, to_eye, globals.sun.xyz, diffuse, f0, roughness) * globals.sun_color.rgb * shade;
    color += diffuse * around(normal);
    // The surroundings mirrored, blurred on rough surfaces.
    let mirrored = reflect(-to_eye, normal);
    let n_v = max(dot(normal, to_eye), 0.0);
    let edge = max(vec3<f32>(1.0 - roughness), f0) - f0;
    let fresnel = f0 + edge * pow(1.0 - n_v, 5.0);
    let surroundings = mix(sky(mirrored), around(mirrored), roughness);
    color += surroundings * fresnel * globals.zenith.w * (1.0 + metallic);

    let count = u32(globals.ground.w);
    for (var i = 0u; i < count; i++) {
        let light = globals.lights[i];
        let offset = light.position.xyz - in.world;
        let distance = length(offset);
        let fade = clamp(1.0 - distance / light.position.w, 0.0, 1.0);
        let towards = offset / max(distance, 0.001);
        color += reflected(normal, to_eye, towards, diffuse, f0, roughness) * light.color.rgb * fade * fade;
    }
    color += albedo * in.material.z * 2.0;
    // What glows on its own, and the brightest reflections.
    let bright = max(color.r, max(color.g, color.b));
    let shining = in.material.z + max(bright - 2.2, 0.0) * 0.5;

    let distance = length(globals.eye.xyz - in.world);
    let haze = 1.0 - exp(-max(distance - globals.view.z, 0.0) * globals.view.w);
    color = mix(color, sky(normalize(vec3<f32>(-to_eye.x, 0.02, -to_eye.z))), haze);
    return finish(color, shining * (1.0 - haze));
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
    let direction = normalize(ray);
    let sun_disc = pow(max(dot(direction, globals.sun.xyz), 0.0), 600.0);
    return finish(sky(direction), sun_disc);
}
