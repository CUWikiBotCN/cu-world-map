@group(0) @binding(0) var<uniform> view: mat4x4<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) extent: vec2<f32>,
    @location(2) @interpolate(flat) band: u32,
    @location(3) @interpolate(flat) edges: u32,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32, @location(0) bounds: vec4<f32>,
           @location(1) band: u32, @location(2) edges: u32) -> VertexOut {
    let corners = array(vec2f(0,0), vec2f(1,0), vec2f(0,1), vec2f(0,1), vec2f(1,0), vec2f(1,1));
    let extent = bounds.zw - bounds.xy;
    let local = corners[index] * extent;
    return VertexOut(view * vec4f(bounds.xy + local, 0, 1), local, extent, band, edges);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let units_per_pixel = fwidth(in.local);
    let low = in.local / units_per_pixel;
    let high = (in.extent - in.local) / units_per_pixel;
    if in.band == 4u {
        let edge = min(low, high);
        let along = select(low.x, low.y, edge.x < edge.y);
        if min(edge.x, edge.y) >= 2.0 || fract(along / 10.0) >= 0.6 { discard; }
        return vec4f(0.10, 0.68, 0.44, 1.0);
    }

    // Each shared edge belongs to one cell. Include the far map edges explicitly.
    let border = min(low.x, low.y) < 1.0 ||
        ((in.edges & 1u) != 0u && high.x < 1.0) || ((in.edges & 2u) != 0u && high.y < 1.0);
    let colors = array(vec3f(0.10,0.68,0.24), vec3f(0.95,0.68,0.08),
                       vec3f(0.22,0.36,0.51), vec3f(0.40,0.40,0.40));
    let fills = array(0.22,0.22,0.18,0.08);
    let lines = array(0.7,0.7,0.5,0.3);
    return vec4f(colors[in.band], select(fills[in.band], lines[in.band], border));
}
