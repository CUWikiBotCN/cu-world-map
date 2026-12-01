struct Camera {
    center: vec2<f32>,
    clip_per_pixel: vec2<f32>,
    scale: f32,
}
@group(0) @binding(0) var<uniform> camera: Camera;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) offset: vec2<f32>,
}

@vertex fn vs_main(@builtin(vertex_index) index: u32, @location(0) world: vec2<f32>) -> Vertex {
    let corners = array(vec2f(-1,-1), vec2f(1,-1), vec2f(-1,1), vec2f(-1,1), vec2f(1,-1), vec2f(1,1));
    let offset = corners[index] * 7.0;
    return Vertex(vec4f(((world - camera.center) * camera.scale + offset) * camera.clip_per_pixel, 0, 1), offset);
}

@fragment fn fs_main(in: Vertex) -> @location(0) vec4<f32> {
    let radius = length(in.offset);
    if radius < 3.0 || radius > 7.0 { discard; }
    if radius < 4.0 || radius > 6.0 { return vec4f(0.03, 0.025, 0.01, 1); }
    return vec4f(1, 0.69, 0.03, 1);
}
