struct BlurUniforms {
    offset: vec2<f32>,
    _padding: vec2<f32>,
};

@group(0) @binding(0) var<uniform> blur: BlurUniforms;
@group(0) @binding(1) var source_texture: texture_2d<f32>;
@group(0) @binding(2) var source_sampler: sampler;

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
    let weights = array<f32, 9>(
        0.01621622,
        0.05405405,
        0.12162162,
        0.19459459,
        0.22702703,
        0.19459459,
        0.12162162,
        0.05405405,
        0.01621622,
    );
    var color = vec3<f32>(0.0, 0.0, 0.0);
    for (var i = -4; i <= 4; i = i + 1) {
        let uv = in.uv + blur.offset * f32(i);
        color += textureSample(source_texture, source_sampler, uv).rgb * weights[i + 4];
    }
    return vec4<f32>(color, 1.0);
}

@fragment
fn fs_upsample(in: VertexOut) -> @location(0) vec4<f32> {
    return textureSample(source_texture, source_sampler, in.uv);
}
