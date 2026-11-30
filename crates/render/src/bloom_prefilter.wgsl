struct PrefilterUniforms {
    threshold: f32,
    knee: f32,
    clamp: f32,
    _padding: f32,
};

@group(0) @binding(0) var<uniform> prefilter: PrefilterUniforms;
@group(0) @binding(1) var scene_texture: texture_2d<f32>;
@group(0) @binding(2) var scene_sampler: sampler;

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
    let sampled = textureSample(scene_texture, scene_sampler, in.uv).rgb;
    let color = min(sampled, vec3<f32>(prefilter.clamp));
    let brightness = max(color.r, max(color.g, color.b));
    let soft = clamp(brightness - prefilter.threshold + prefilter.knee, 0.0, 2.0 * prefilter.knee);
    let soft_value = soft * soft / (4.0 * prefilter.knee + 1e-4);
    let multiplier = max(brightness - prefilter.threshold, soft_value) / max(brightness, 1e-4);
    return vec4<f32>(max(color * multiplier, vec3<f32>(0.0)), 1.0);
}
