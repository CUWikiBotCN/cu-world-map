struct Uniforms {
    view: mat4x4<f32>,
    light_rect: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(1) @binding(0) var light_map: texture_2d<f32>;
@group(1) @binding(1) var light_sampler: sampler;
@group(2) @binding(0) var liquid_textures: texture_2d_array<f32>;
@group(2) @binding(1) var liquid_repeat_sampler: sampler;
@group(2) @binding(2) var liquid_mirror_sampler: sampler;

struct InstanceIn {
    @location(0) center: vec2<f32>,
    @location(1) axis_x: vec2<f32>,
    @location(2) axis_y: vec2<f32>,
    @location(3) uv: vec4<f32>,
    @location(4) color: vec4<f32>,
    @location(5) flags: u32,
    @location(6) kind_surface: vec2<f32>,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) flags: u32,
    @location(3) world: vec2<f32>,
    @location(4) @interpolate(flat) kind: u32,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32, instance: InstanceIn) -> VertexOut {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
    );
    let corner = corners[vertex_index];
    let local = (corner + vec2<f32>(1.0, 1.0)) * 0.5;
    var out: VertexOut;
    let world = instance.center + instance.axis_x * corner.x + instance.axis_y * corner.y;
    out.position = uniforms.view * vec4<f32>(world, 0.0, 1.0);
    out.local = local;
    out.color = instance.color;
    out.flags = instance.flags;
    out.world = world;
    out.kind = u32(max(instance.kind_surface.x, 0.0));
    return out;
}

fn sample_liquid(layer: i32, uv: vec2<f32>, mirror: bool) -> vec4<f32> {
    let coordinate = vec2<f32>(uv.x, 1.0 - uv.y);
    if (mirror) {
        return textureSampleLevel(
            liquid_textures,
            liquid_mirror_sampler,
            coordinate,
            layer,
            0.0,
        );
    }
    return textureSampleLevel(
        liquid_textures,
        liquid_repeat_sampler,
        coordinate,
        layer,
        0.0,
    );
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let span = max(uniforms.light_rect.zw - uniforms.light_rect.xy, vec2<f32>(1e-6, 1e-6));
    let light_uv = vec2<f32>(
        (in.world.x - uniforms.light_rect.x) / span.x,
        1.0 - (in.world.y - uniforms.light_rect.y) / span.y,
    );
    let light = textureSample(light_map, light_sampler, light_uv);
    let mask = sample_liquid(9, in.local, true).a;
    let screen_size = max(uniforms.params.yz, vec2<f32>(1.0, 1.0));
    let screen_uv = vec2<f32>(
        in.world.x / screen_size.x,
        1.0 - in.world.y / screen_size.y,
    );
    var rgb = vec3<f32>(1.0);
    var alpha = 1.0;
    switch in.kind {
        case 0u: {
            let c = sample_liquid(0, screen_uv + vec2<f32>(0.1, 0.1), true);
            rgb = c.rgb;
            alpha = 0.65 + 0.35 * c.b;
        }
        case 1u: {
            let c = sample_liquid(1, screen_uv + vec2<f32>(0.1, 0.1), true);
            rgb = c.rgb * vec3<f32>(0.54, 1.51, 0.63);
            alpha = max(0.8 + 0.2 * c.b, 0.0);
        }
        case 2u: {
            let c = sample_liquid(2, screen_uv + vec2<f32>(0.06, 0.06), true);
            rgb = 2.0 * c.rgb;
            alpha = 0.95 + 0.05 * c.b;
        }
        case 3u: {
            let c = sample_liquid(3, screen_uv + vec2<f32>(0.02, 0.02), true);
            rgb = c.rgb * vec3<f32>(1.0, 0.459832, 0.108526);
            alpha = 0.9 + 0.1 * c.b;
        }
        case 4u: {
            let c = sample_liquid(4, screen_uv + vec2<f32>(0.1, 0.1), true);
            rgb = ((c.rgb - vec3<f32>(0.217638)) * 0.4 + vec3<f32>(0.217638))
                * vec3<f32>(0.591114, 0.488356, 0.425611);
            alpha = 0.65 + 0.35 * c.b;
        }
        case 5u: {
            let noise = sample_liquid(7, in.world * vec2<f32>(0.01, 0.015), false).r;
            let uv = in.world * 0.025 + vec2<f32>((noise - 0.3) * 0.18) + vec2<f32>(0.8, 0.0);
            let base = sample_liquid(5, uv, true);
            let emission = sample_liquid(8, uv, false).rgb;
            let factor = select(vec3<f32>(1.0), max(light.rgb, emission), uniforms.params.x > 0.5);
            return vec4<f32>(base.rgb * factor, base.a);
        }
        default: {
            let c = sample_liquid(6, in.world * vec2<f32>(0.035, 0.035), false);
            rgb = c.rgb;
            alpha = 1.0;
        }
    }
    rgb *= in.color.rgb;
    alpha *= in.color.a;
    if (in.kind < 5u) {
        alpha *= mask;
    }
    let use_light = ((in.flags & 2u) != 0u) && (uniforms.params.x > 0.5);
    let factor = select(vec3<f32>(1.0, 1.0, 1.0), light.rgb, use_light);
    return vec4<f32>(rgb * factor, alpha);
}
