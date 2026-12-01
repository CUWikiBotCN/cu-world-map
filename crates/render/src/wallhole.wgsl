struct Uniforms {
    view: mat4x4<f32>,
    light_rect: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var mask_texture: texture_2d<f32>;
@group(0) @binding(2) var mask_sampler: sampler;

@group(1) @binding(0) var ground_texture: texture_2d<f32>;
@group(1) @binding(1) var<uniform> layer_uv_scale: vec2<f32>;
@group(1) @binding(2) var sky_texture: texture_2d<f32>;
@group(1) @binding(3) var sky_sampler: sampler;

struct InstanceIn {
    @location(0) center: vec2<f32>,
    @location(1) axis_x: vec2<f32>,
    @location(2) axis_y: vec2<f32>,
    @location(3) uv: vec4<f32>,
    @location(4) tint: vec4<f32>,
    @location(5) top: vec4<f32>,
    @location(6) ground: vec4<f32>,
    @location(7) hole_center: vec2<f32>,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world: vec2<f32>,
    @location(2) tint: vec4<f32>,
    @location(3) top: vec4<f32>,
    @location(4) ground: vec4<f32>,
    @location(5) hole_center: vec2<f32>,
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
    out.uv = mix(instance.uv.xy, instance.uv.zw, local);
    out.world = world;
    out.tint = instance.tint;
    out.top = instance.top;
    out.ground = instance.ground;
    out.hole_center = instance.hole_center;
    return out;
}

fn hash01(ix: i32, iy: i32) -> f32 {
    let a = bitcast<u32>(iy) ^ 0x41C64E6Du;
    var c = a * (a + bitcast<u32>(ix));
    c = c ^ (c >> 5u);
    c = c * 0x27D4EB2Du;
    return f32(c >> 8u) / 16777216.0;
}

fn value_noise(x: f32, y: f32, scale: f32) -> f32 {
    let px = x * scale;
    let py = y * scale;
    let ix = floor(px);
    let iy = floor(py);
    let fx0 = px - ix;
    let fy0 = py - iy;
    let fx = fx0 * fx0 * (3.0 - 2.0 * fx0);
    let fy = fy0 * fy0 * (3.0 - 2.0 * fy0);
    let ixi = i32(ix);
    let iyi = i32(iy);
    let v00 = hash01(ixi, iyi);
    let v10 = hash01(ixi + 1, iyi);
    let v01 = hash01(ixi, iyi + 1);
    let v11 = hash01(ixi + 1, iyi + 1);
    let bottom = v00 + (v10 - v00) * fx;
    let top = v01 + (v11 - v01) * fx;
    return bottom + (top - bottom) * fy;
}

fn to_linear(color: vec3<f32>) -> vec3<f32> {
    let low = color / 12.92;
    let high = pow((color + 0.055) / 1.055, vec3<f32>(2.4, 2.4, 2.4));
    return select(low, high, color > vec3<f32>(0.04045, 0.04045, 0.04045));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let sky = textureSample(sky_texture, sky_sampler, in.uv);
    if (sky.a <= 0.0) {
        discard;
    }
    return vec4<f32>(sky.rgb * to_linear(in.tint.rgb), sky.a * in.tint.a);
}

// Same sRGB gradient, noise, horizon and moon as the CPU viewport bake.
fn wallhole_sky(uv: vec2<f32>, aspect: f32, top: vec3<f32>, ground: vec3<f32>) -> vec3<f32> {
    let height = 1.0 - clamp(uv.y, 0.0, 1.0);
    let weight = height * height;
    let ny = 1.0 - uv.y;
    let noise = value_noise(uv.x, ny, 37.5) * 0.125
        + value_noise(uv.x, ny, 18.75) * 0.25
        + value_noise(uv.x, ny, 9.375) * 0.5;
    let shaped = (noise * 0.64 - 0.217638) * 1.25 + 0.217638;
    var color = ground + weight * (top - ground) + vec3<f32>(shaped * weight);
    let size = vec2<f32>(textureDimensions(ground_texture));
    let coord = vec2<i32>(clamp(uv * size, vec2<f32>(0.0), size - vec2<f32>(1.0)));
    let horizon = textureLoad(ground_texture, coord, 0);
    color += (horizon.rgb - color) * horizon.a;
    let moon = vec2<f32>((uv.x * 2.0 - 1.0) * aspect + 0.7, (ny * 2.0 - 1.0) - 0.5);
    let t = clamp((length(moon) - 0.05) * 20.0, 0.0, 1.0);
    let blend = t * t * (3.0 - 2.0 * t);
    return clamp(vec3<f32>(1.0) + blend * (color - 1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_layer(in: VertexOut) -> @location(0) vec4<f32> {
    let alpha = textureSample(mask_texture, mask_sampler, in.uv).a;
    if (alpha <= 0.0) {
        discard;
    }
    let uv = vec2<f32>(0.5) + in.world * layer_uv_scale;
    let sky = wallhole_sky(uv, 1.0, in.top.rgb, in.ground.rgb);
    return vec4<f32>(to_linear(sky) * to_linear(in.tint.rgb), alpha * in.tint.a);
}
