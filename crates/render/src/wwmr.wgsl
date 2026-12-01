struct WwmrUniforms {
    light_rect: vec4<f32>,
    origin: vec2<f32>,
    scale: f32,
    inv_size: vec4<f32>,
    color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> wwmr: WwmrUniforms;
@group(0) @binding(1) var cookie_texture: texture_2d<f32>;
@group(0) @binding(2) var cookie_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOut {
    let positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let position = positions[vertex_index];
    var out: VertexOut;
    out.position = vec4<f32>(position, 0.0, 1.0);
    out.uv = vec2<f32>((position.x + 1.0) * 0.5, (1.0 - position.y) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let world = vec2<f32>(
        mix(wwmr.light_rect.x, wwmr.light_rect.z, in.uv.x),
        mix(wwmr.light_rect.y, wwmr.light_rect.w, 1.0 - in.uv.y),
    );
    let local = (world * wwmr.scale - wwmr.origin) * wwmr.inv_size.xy;
    let coordinate = vec2<f32>(local.x, 1.0 - local.y);
    let cookie = textureSample(cookie_texture, cookie_sampler, coordinate).rgb;
    return vec4<f32>(cookie * wwmr.color.rgb, 0.0);
}
