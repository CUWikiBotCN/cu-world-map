struct Camera {
    view: mat4x4<f32>,
    light_rect: vec4<f32>,
    params: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> object_visible: array<u32>;
@group(0) @binding(2) var<storage, read> type_visible: array<u32>;

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) object_id: u32,
    @location(2) type_id: u32,
    @location(3) flags: u32,
}

fn hidden(vertex: VertexIn) -> bool {
    if ((type_visible[vertex.type_id >> 5u] & (1u << (vertex.type_id & 31u))) == 0u) {
        return true;
    }
    let id = vertex.object_id;
    if (id == 0u || (object_visible[id >> 5u] & (1u << (id & 31u))) == 0u) {
        return true;
    }
    if ((vertex.flags & 8u) != 0u) {
        let category = (vertex.flags >> 4u) & 3u;
        if ((u32(camera.params.w) & (1u << category)) == 0u) {
            return true;
        }
    }
    return false;
}

@vertex
fn vs_main(in: VertexIn) -> @builtin(position) vec4<f32> {
    if (hidden(in)) {
        return vec4<f32>(2.0, 2.0, 2.0, 1.0);
    }
    return camera.view * vec4<f32>(in.position, 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(0.10, 0.68, 0.44, 1.0);
}
