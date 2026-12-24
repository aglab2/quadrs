struct Camera {
    view_proj: mat4x4<f32>,
    eye: vec3<f32>,
    depth_offset: f32,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var surface: texture_2d<f32>;
@group(1) @binding(1) var surface_sampler: sampler;

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

struct MeshIn {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
}

@vertex
fn mesh_vertex(in: MeshIn) -> MeshOut {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    var out: MeshOut;
    out.clip = camera.view_proj * model * vec4<f32>(in.position, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    return out;
}

@fragment
fn mesh_fragment(in: MeshOut) -> @location(0) vec4<f32> {
    let color = textureSample(surface, surface_sampler, in.uv) * in.color;
    if color.a < 0.5 {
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
        let eye_height = dot(lift / height, camera.eye - position);
        let behind = eye_height - height;
        let remaining = select(behind, max(behind, 0.5 * height), eye_height > 0.0);
        out.clip.z += camera.depth_offset * height / remaining;
    }
    out.color = color;
    return out;
}

@fragment
fn line_fragment(in: LineOut) -> @location(0) vec4<f32> {
    return in.color;
}
