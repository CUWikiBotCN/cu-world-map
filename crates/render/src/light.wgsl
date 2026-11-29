struct Uniforms {
    view: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var falloff: texture_2d<f32>;

struct LightIn {
    @location(0) center: vec2<f32>,
    @location(1) outer: f32,
    @location(2) inner: f32,
    @location(3) color: vec4<f32>,
    @location(4) direction: vec2<f32>,
    @location(5) angles: vec2<f32>,
    @location(6) falloff_intensity: f32,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec2<f32>,
    @location(1) center: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) params: vec4<f32>,
    @location(4) direction: vec2<f32>,
    @location(5) falloff_intensity: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32, light: LightIn) -> VertexOut {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
    );
    let world = light.center + corners[vertex_index] * light.outer;
    var out: VertexOut;
    out.position = uniforms.view * vec4<f32>(world, 0.0, 1.0);
    out.world = world;
    out.center = light.center;
    out.color = light.color;
    out.params = vec4<f32>(light.outer, light.inner, light.angles.y, light.angles.x);
    out.direction = light.direction;
    out.falloff_intensity = light.falloff_intensity;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let delta = in.world - in.center;
    let distance = length(delta);
    let outer = max(in.params.x, 1e-6);
    let inner = min(in.params.y, outer * 0.999);
    var attenuation = clamp((1.0 - distance / outer) / (1.0 - inner / outer), 0.0, 1.0);

    let outer_angle = in.params.z;
    if (outer_angle < 1.0) {
        let direction = normalize(in.direction);
        let cos_theta = clamp(dot(delta / max(distance, 1e-6), direction), -1.0, 1.0);
        let angle = acos(cos_theta) / 3.141592653589793;
        let inner_angle = in.params.w;
        attenuation *= clamp(
            (outer_angle - angle) / max(outer_angle - inner_angle, 1e-6),
            0.0,
            1.0,
        );
    }

    let dimensions = vec2<i32>(textureDimensions(falloff));
    let row = i32(round(clamp(in.falloff_intensity, 0.0, 1.0) * f32(dimensions.y - 1)));
    let column = i32(round(attenuation * f32(dimensions.x - 1)));
    let lookup = textureLoad(falloff, vec2<i32>(column, row), 0);
    return vec4<f32>(in.color.rgb * lookup.r, 0.0);
}
