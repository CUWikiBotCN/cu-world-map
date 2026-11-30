struct PostUniforms {
    steps: f32,
    brightness: f32,
    exposure: f32,
    lut_size: f32,
    lift: f32,
};

@group(0) @binding(0) var<uniform> post: PostUniforms;
@group(0) @binding(1) var scene_texture: texture_2d<f32>;
@group(0) @binding(2) var scene_sampler: sampler;
@group(0) @binding(3) var lut_texture: texture_3d<f32>;
@group(0) @binding(4) var lut_sampler: sampler;
@group(0) @binding(5) var bloom_texture: texture_2d<f32>;
@group(0) @binding(6) var bloom_sampler: sampler;
@group(0) @binding(7) var<uniform> bloom: BloomUniforms;

struct BloomUniforms {
    scale: vec3<f32>,
    enabled: f32,
};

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
    var color = textureSample(scene_texture, scene_sampler, in.uv).rgb;
    if (bloom.enabled > 0.5) {
        color += textureSample(bloom_texture, bloom_sampler, in.uv).rgb * bloom.scale;
    }
    if (post.lut_size > 0.5) {
        let exposed = clamp(color * post.exposure, vec3<f32>(0.0), vec3<f32>(1.0));
        let coordinate = (exposed * (post.lut_size - 1.0) + vec3<f32>(0.5)) / post.lut_size;
        color = textureSample(lut_texture, lut_sampler, coordinate).rgb;
    }
    if (post.lift > 0.0) {
        color = pow(max(color, vec3<f32>(0.0)), vec3<f32>(1.0 / (1.0 + post.lift)));
    }
    if (post.steps < 0.5) {
        return vec4<f32>(color, 1.0);
    }
    let linear = clamp(color, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 1.0, 1.0));
    let quantized = floor(linear * post.steps) / post.steps;
    let brightened = mix(quantized, sqrt(quantized), post.brightness);
    return vec4<f32>(brightened, 1.0);
}
