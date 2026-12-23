@group(0) @binding(0) var frame: texture_2d<f32>;

override linear_target: bool = false;

@vertex
fn blit_vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

struct Origin {
    offset: vec2<f32>,
}

@group(0) @binding(1) var<uniform> origin: Origin;

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

@fragment
fn blit_fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let limit = vec2<i32>(textureDimensions(frame)) - 1;
    let texel = clamp(vec2<i32>(position.xy - origin.offset), vec2<i32>(0), limit);
    let color = textureLoad(frame, texel, 0).rgb;
    if linear_target {
        return vec4<f32>(to_linear(color), 1.0);
    }
    return vec4<f32>(color, 1.0);
}
