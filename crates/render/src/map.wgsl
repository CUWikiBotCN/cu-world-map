struct Uniforms {
    view: mat4x4<f32>,
    light_rect: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

@group(1) @binding(0) var light_map: texture_2d<f32>;
@group(1) @binding(1) var light_sampler: sampler;

@group(2) @binding(0) var<storage, read> visible_types: array<u32>;
@group(3) @binding(0) var<storage, read> visible_objects: array<u32>;

struct InstanceIn {
    @location(0) center: vec2<f32>,
    @location(1) axis_x: vec2<f32>,
    @location(2) axis_y: vec2<f32>,
    @location(3) uv: vec4<f32>,
    @location(4) color: vec4<f32>,
    @location(5) flags: u32,
    @location(6) tile_repeat: vec2<f32>,
    @location(7) type_id: u32,
    @location(8) object_id: u32,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) flags: u32,
    @location(3) world: vec2<f32>,
    @location(4) @interpolate(flat) type_id: u32,
    @location(5) @interpolate(flat) object_id: u32,
    @location(6) @interpolate(flat) atlas_rect: vec4<f32>,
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
    out.local_uv = select(local, local * instance.tile_repeat, (instance.flags & 1u) != 0u);
    out.atlas_rect = instance.uv;
    out.color = instance.color;
    out.flags = instance.flags;
    out.world = world;
    out.type_id = instance.type_id;
    out.object_id = instance.object_id;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let visible_word = visible_types[in.type_id >> 5u];
    if ((visible_word & (1u << (in.type_id & 31u))) == 0u) {
        discard;
    }
    if (in.object_id != 0u) {
        let object_word = visible_objects[in.object_id >> 5u];
        if ((object_word & (1u << (in.object_id & 31u))) == 0u) {
            discard;
        }
    }
    if ((in.flags & 8u) != 0u) {
        let category = (in.flags >> 4u) & 3u;
        let enabled = u32(uniforms.params.w);
        if ((enabled & (1u << category)) == 0u) {
            discard;
        }
    }
    let local = select(in.local_uv, fract(in.local_uv), (in.flags & 1u) != 0u);
    let uv = mix(in.atlas_rect.xy, in.atlas_rect.zw, local);
    // Choose the mip level from continuous coordinates, including across tile boundaries.
    let uv_span = in.atlas_rect.zw - in.atlas_rect.xy;
    let texel = textureSampleGrad(atlas, atlas_sampler, uv,
        dpdx(in.local_uv) * uv_span, dpdy(in.local_uv) * uv_span);
    let span = max(uniforms.light_rect.zw - uniforms.light_rect.xy, vec2<f32>(1e-6, 1e-6));
    let light_uv = vec2<f32>(
        (in.world.x - uniforms.light_rect.x) / span.x,
        1.0 - (in.world.y - uniforms.light_rect.y) / span.y,
    );
    let light = textureSample(light_map, light_sampler, light_uv);
    let use_light = ((in.flags & 2u) != 0u) && (uniforms.params.x > 0.5);
    let factor = select(vec3<f32>(1.0, 1.0, 1.0), light.rgb, use_light);
    return vec4<f32>(texel.rgb * in.color.rgb * factor, texel.a * in.color.a);
}
