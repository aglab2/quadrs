struct Camera {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    // A position if w is 1, the direction towards the viewer if w is 0
    eye: vec4<f32>,
    depth_offset: f32,
    is_lighting_on: u32,
}

override mode: u32 = PLAIN;
override first_color: u32 = 0;
override first_alpha: u32 = 0;
override second_color: u32 = 0;
override second_alpha: u32 = 0;

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var surface: texture_2d<f32>;
@group(1) @binding(1) var surface_sampler: sampler;
@group(1) @binding(2) var second_surface: texture_2d<f32>;
@group(1) @binding(3) var second_sampler: sampler;
@group(1) @binding(4) var<uniform> material: Material;

struct Material {
    environment: vec4<f32>,
    primitive: vec4<f32>,
    second_uv: vec4<f32>,
    primitive_lod: f32,
    lighting: Lighting,
}

struct Light {
    color: vec4<f32>,
    direction: vec4<f32>,
}

struct Lighting {
    ambient: vec4<f32>,
    lights: array<Light, 9>,
    count: u32,
    is_lit: u32,
}

const PLAIN: u32 = 0u;
const OPAQUE: u32 = 1u;
const CUTOUT: u32 = 2u;

struct Sources {
    texel0: vec4<f32>,
    texel1: vec4<f32>,
    shade: vec4<f32>,
}

fn combiner_input(selector: u32, combined: vec4<f32>, sources: Sources) -> vec4<f32> {
    switch selector {
        case 0u: { return combined; }
        case 1u: { return sources.texel0; }
        case 2u: { return sources.texel1; }
        case 3u: { return material.primitive; }
        case 4u: { return sources.shade; }
        case 5u: { return material.environment; }
        case 6u: { return vec4<f32>(1.0); }
        case 8u: { return combined.aaaa; }
        case 9u: { return sources.texel0.aaaa; }
        case 10u: { return sources.texel1.aaaa; }
        case 11u: { return material.primitive.aaaa; }
        case 12u: { return sources.shade.aaaa; }
        case 13u: { return material.environment.aaaa; }
        case 14u: { return vec4<f32>(material.primitive_lod); }
        case 15u: { return vec4<f32>(0.5); }
        default: { return vec4<f32>(0.0); }
    }
}

fn combine(terms: u32, combined: vec4<f32>, sources: Sources) -> vec4<f32> {
    let a = combiner_input(terms & 15u, combined, sources);
    let b = combiner_input((terms >> 4u) & 15u, combined, sources);
    let c = combiner_input((terms >> 8u) & 15u, combined, sources);
    let d = combiner_input((terms >> 12u) & 15u, combined, sources);
    return (a - b) * c + d;
}

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) grayness: f32,
}

struct MeshIn {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) grayness: vec4<f32>,
    @location(8) normal: vec4<f32>,
}

fn shade(in: MeshIn, model: mat4x4<f32>) -> vec4<f32> {
    let lighting = material.lighting;
    if lighting.is_lit == 0u {
        return in.color;
    }
    if camera.is_lighting_on == 0u {
        let color = select(lighting.ambient, lighting.lights[0].color, lighting.count > 0u);
        return vec4<f32>(color.rgb, in.color.a);
    }
    let turned = (camera.view * model * vec4<f32>(in.normal.xyz, 0.0)).xyz;
    let normal = turned * length(in.normal.xyz) / max(length(turned), 1e-6);
    var color = lighting.ambient.rgb;
    for (var i = 0u; i < lighting.count; i++) {
        let light = material.lighting.lights[i];
        color += light.color.rgb * max(dot(normal, light.direction.xyz), 0.0);
    }
    return vec4<f32>(min(color, vec3<f32>(1.0)), in.color.a);
}

@vertex
fn mesh_vertex(in: MeshIn) -> MeshOut {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    var out: MeshOut;
    out.clip = camera.view_proj * model * vec4<f32>(in.position, 1.0);
    out.uv = in.uv;
    out.color = shade(in, model);
    out.grayness = in.grayness.x;
    return out;
}

@fragment
fn mesh_fragment(in: MeshOut) -> @location(0) vec4<f32> {
    let color = mesh_color(in);
    let gray = 0.25 + 0.35 * dot(color.rgb, vec3<f32>(0.299, 0.587, 0.114));
    return vec4<f32>(mix(color.rgb, vec3<f32>(gray), in.grayness), color.a);
}

fn mesh_color(in: MeshOut) -> vec4<f32> {
    let texel0 = textureSample(surface, surface_sampler, in.uv);
    let second_uv = in.uv * material.second_uv.xy + material.second_uv.zw;
    let texel1 = textureSample(second_surface, second_sampler, second_uv);
    if mode == PLAIN {
        let color = texel0 * in.color;
        if color.a < 0.5 {
            discard;
        }
        return color;
    }
    let sources = Sources(texel0, texel1, in.color);
    let none = vec4<f32>(0.0);
    let first = vec4<f32>(
        combine(first_color, none, sources).rgb,
        combine(first_alpha, none, sources).a,
    );
    let second = vec4<f32>(
        combine(second_color, first, sources).rgb,
        combine(second_alpha, first, sources).a,
    );
    let color = clamp(second, vec4<f32>(0.0), vec4<f32>(1.0));
    if mode == OPAQUE {
        return vec4<f32>(color.rgb, 1.0);
    }
    if color.a < select(0.004, 0.5, mode == CUTOUT) {
        discard;
    }
    return color;
}

struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn line_vertex(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>) -> LineOut {
    var out: LineOut;
    out.clip = camera.view_proj * vec4<f32>(position, 1.0);
    out.color = color;
    return out;
}

@vertex
fn outline_vertex(in: MeshIn) -> LineOut {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    var out: LineOut;
    out.clip = camera.view_proj * model * vec4<f32>(in.position, 1.0);
    out.clip.z -= 0.00002 * out.clip.w;
    out.color = in.color;
    return out;
}

const BOX_CORNERS = array<u32, 36>(
    0, 1, 3, 0, 3, 2,
    4, 5, 7, 4, 7, 6,
    0, 1, 5, 0, 5, 4,
    2, 3, 7, 2, 7, 6,
    0, 2, 6, 0, 6, 4,
    1, 3, 7, 1, 7, 5,
);

@vertex
fn box_vertex(
    @builtin(vertex_index) index: u32,
    @location(0) low: vec3<f32>,
    @location(1) high: vec3<f32>,
    @location(2) color: vec4<f32>,
) -> LineOut {
    var corners = BOX_CORNERS;
    let corner = (vec3<u32>(corners[index]) >> vec3<u32>(0, 1, 2)) & vec3<u32>(1);
    var out: LineOut;
    out.clip = camera.view_proj * vec4<f32>(select(low, high, corner == vec3<u32>(1)), 1.0);
    out.color = color;
    return out;
}

@vertex
fn strip_vertex(
    @location(0) position: vec3<f32>,
    @location(1) lift: vec3<f32>,
    @location(2) color: vec4<f32>,
) -> LineOut {
    var out: LineOut;
    out.clip = camera.view_proj * vec4<f32>(position, 1.0);
    let height = length(lift);
    if height > 0.0 {
        let eye_height = dot(lift / height, camera.eye.xyz - position * camera.eye.w);
        let behind = eye_height - height * camera.eye.w;
        let least = select(0.1, 0.5 * height, camera.eye.w > 0.0);
        let remaining = select(min(behind, -least), max(behind, least), eye_height > 0.0);
        out.clip.z += camera.depth_offset * height / remaining;
    }
    out.color = color;
    return out;
}

@fragment
fn line_fragment(in: LineOut) -> @location(0) vec4<f32> {
    return in.color;
}
