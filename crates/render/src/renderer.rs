//! wgpu resources and draw order for the map.
//!
//! Core map drawing uses render pipelines only; no compute pass and no
//! per-object JavaScript calls. Lighting uses the same approach: point lights
//! are drawn additively into a small linear light map, then lit sprites sample
//! it. A WebGL fallback can reuse the same scene instances.

use bytemuck::{Pod, Zeroable};
use cu_world_map_core::{WallholeMode, WwmrMode};
use wgpu::util::DeviceExt;

use crate::ViewCamera;
use crate::scene::{Instance, Lighting, PointLight, Scene, WallHole};
use crate::visibility::bit_set;

const CULL_MARGIN: f32 = 4.0;
const LIGHT_PPU: f32 = 2.0;
const MAX_LIGHT_MAP: u32 = 2048;
const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Ordered draw layers. Adding an overlay means adding a variant and an entry,
/// not editing every other layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapLayer {
    Background,
    ChunkBackgrounds,
    Wallhole,
    BelowObjects,
    LiquidBelow,
    Terrain,
    LiquidAbove,
    AboveObjects,
    SyncTrust,
    HostSyncedOverlay,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OutlineVertex {
    position: [f32; 2],
    object_id: u32,
    type_id: u32,
    flags: u32,
}

impl OutlineVertex {
    const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Uint32,
            2 => Uint32,
            3 => Uint32
        ],
    };
}

const DEFAULT_LAYERS: &[MapLayer] = &[
    MapLayer::Background,
    MapLayer::ChunkBackgrounds,
    MapLayer::Wallhole,
    MapLayer::BelowObjects,
    MapLayer::LiquidBelow,
    MapLayer::Terrain,
    MapLayer::LiquidAbove,
    MapLayer::AboveObjects,
    MapLayer::SyncTrust,
    MapLayer::HostSyncedOverlay,
];

fn srgb_to_linear(value: f32) -> f64 {
    if value <= 0.04045 {
        (value / 12.92) as f64
    } else {
        (((value + 0.055) / 1.055).powf(2.4)) as f64
    }
}

fn resolve_background(
    export: wgpu::Color,
    settings: &cu_world_map_core::BackgroundSettings,
) -> wgpu::Color {
    if settings.follow_export {
        return export;
    }
    settings
        .color
        .map(|[r, g, b]| wgpu::Color {
            r: srgb_to_linear(f32::from(r) / 255.0),
            g: srgb_to_linear(f32::from(g) / 255.0),
            b: srgb_to_linear(f32::from(b) / 255.0),
            a: 1.0,
        })
        .unwrap_or(export)
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    liquid_pipeline: wgpu::RenderPipeline,
    liquid_shader_pipeline: Option<wgpu::RenderPipeline>,
    liquid_texture_bind_group: Option<wgpu::BindGroup>,
    _liquid_texture: Option<wgpu::Texture>,
    blit_pipeline: wgpu::RenderPipeline,
    light_pipeline: wgpu::RenderPipeline,
    volume_pipeline: wgpu::RenderPipeline,
    wwmr_pipeline: wgpu::RenderPipeline,
    wwmr_bind_group: Option<wgpu::BindGroup>,
    wwmr_uniform: wgpu::Buffer,
    wwmr_origins: WwmrOrigins,
    wwmr_mode: WwmrMode,
    wwmr_inv_size: [f32; 2],
    wwmr_color: [f32; 3],
    _wwmr_texture: Option<wgpu::Texture>,
    post_pipeline: wgpu::RenderPipeline,
    post_layout: wgpu::BindGroupLayout,
    post_uniform: wgpu::Buffer,
    post_sampler: wgpu::Sampler,
    bloom_settings: Option<crate::bloom::BloomSettings>,
    bloom_prefilter_pipeline: wgpu::RenderPipeline,
    bloom_blur_pipeline: wgpu::RenderPipeline,
    bloom_up_pipeline: wgpu::RenderPipeline,
    bloom_layout: wgpu::BindGroupLayout,
    bloom_sampler: wgpu::Sampler,
    bloom: Option<BloomGpu>,
    dummy_bloom_view: wgpu::TextureView,
    post_bloom_uniform: wgpu::Buffer,
    _dummy_bloom_texture: wgpu::Texture,
    post_steps: f32,
    post_brightness: f32,
    export_post_steps: f32,
    export_post_brightness: f32,
    grading_size: f32,
    grading_exposure: f32,
    post_enabled: bool,
    post_grading: bool,
    post_bloom: bool,
    post_posterize: bool,
    post_bloom_scale: f32,
    ambient_base: wgpu::Color,
    export_background: wgpu::Color,
    show_backgrounds: bool,
    show_terrain: bool,
    show_liquids: bool,
    liquid_shading: cu_world_map_core::LiquidShading,
    category_mask: u32,
    grading_sampler: wgpu::Sampler,
    grading_view: wgpu::TextureView,
    _grading_texture: Option<wgpu::Texture>,
    scene_target: Option<SceneTarget>,
    bind_group: wgpu::BindGroup,
    blit_layout: wgpu::BindGroupLayout,
    light_map_layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    light_uniform: wgpu::Buffer,
    volume_uniform: wgpu::Buffer,
    _atlas: wgpu::Texture,
    tiled_bindings: Vec<[wgpu::BindGroup; 2]>,
    bind_group_pixel: wgpu::BindGroup,
    pixel_sampler: bool,
    _falloff: Option<wgpu::Texture>,
    visibility_buffer: wgpu::Buffer,
    visibility_bind_group: wgpu::BindGroup,
    type_meta: Vec<crate::scene::TypeMeta>,
    search: crate::search::SearchOverlay,
    visible_types: Vec<u32>,
    visible_objects: Vec<u32>,
    object_visibility_buffer: wgpu::Buffer,
    object_visibility_bind_group: wgpu::BindGroup,
    object_meta: Vec<crate::scene::ObjectMeta>,
    client_export: bool,
    observer_default_hidden: bool,
    pick_index: std::sync::Arc<crate::pick::PickIndex>,
    layers: Vec<MapLayer>,
    chunks: Vec<ChunkGpu>,
    backdrop: wgpu::Buffer,
    backgrounds: SpriteBatch,
    background_count: u32,
    wallholes: Option<WallHoleGpu>,
    wallhole_mode: WallholeMode,
    below: SpriteBatch,
    below_count: u32,
    below_wall_splits: [u32; 2],
    above: SpriteBatch,
    above_count: u32,
    host_synced: Option<wgpu::Buffer>,
    sync_trust: Option<crate::sync_trust::SyncTrustLayer>,
    show_sync_trust: bool,
    host_synced_count: u32,
    host_synced_pipeline: wgpu::RenderPipeline,
    host_synced_bind_group: wgpu::BindGroup,
    show_host_synced_overlay: bool,
    background: wgpu::Color,
    has_liquids: bool,
    liquid_layers: [Option<LiquidLayer>; 2],
    lighting_available: bool,
    lighting_enabled: bool,
    ambient: wgpu::Color,
    light_bind_group: Option<wgpu::BindGroup>,
    volume_bind_group: Option<wgpu::BindGroup>,
    light_instances: Option<wgpu::Buffer>,
    light_count: u32,
    volume_instances: Option<wgpu::Buffer>,
    volume_count: u32,
    point_lights: Vec<crate::scene::PointLight>,
    volume_lights: Vec<crate::scene::PointLight>,
    volume_groups: Vec<crate::scene::VolumeGroup>,
    visible_volume_offsets: Vec<u32>,
    light_sampler: wgpu::Sampler,
    white_light_bind_group: wgpu::BindGroup,
    light_map: Option<LightMapGpu>,
}

struct ChunkGpu {
    min: [f32; 2],
    max: [f32; 2],
    buffer: Option<wgpu::Buffer>,
    block_count: u32,
    liquid_below_count: u32,
    liquid_above_count: u32,
}

struct WallHoleGpu {
    viewport_pipeline: wgpu::RenderPipeline,
    layer_pipeline: wgpu::RenderPipeline,
    sky_instances: wgpu::Buffer,
    flat_instances: wgpu::Buffer,
    count: u32,
    bind_group: wgpu::BindGroup,
    _ground: wgpu::Texture,
    _sky: wgpu::Texture,
}

struct LiquidLayer {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

struct SceneTarget {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

struct BloomGpu {
    width: u32,
    height: u32,
    levels: Vec<BloomLevel>,
    prefilter_uniform: wgpu::Buffer,
}
struct BloomLevel {
    view: wgpu::TextureView,
    blur: Option<BloomBlur>,
}
struct BloomBlur {
    scratch: wgpu::TextureView,
    horizontal: wgpu::BindGroup,
    vertical: wgpu::BindGroup,
    upsample: wgpu::BindGroup,
}

struct LightMapGpu {
    width: u32,
    height: u32,
    world_rect: [f32; 4],
    camera: ViewCamera,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view: [[f32; 4]; 4],
    light_rect: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightUniform {
    view: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostUniforms {
    steps: f32,
    brightness: f32,
    exposure: f32,
    lut_size: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct WwmrUniforms {
    light_rect: [f32; 4],
    origin: [f32; 2],
    scale: f32,
    _padding: f32,
    inv_size: [f32; 4],
    color: [f32; 4],
}

#[derive(Default)]
struct WwmrOrigins {
    native: [f32; 2],
    per_point: [f32; 2],
}

impl WwmrOrigins {
    fn mapping(&self, mode: WwmrMode) -> Option<([f32; 2], f32)> {
        match mode {
            WwmrMode::Native => Some((self.native, 1.0)),
            WwmrMode::PerPoint => Some((self.per_point, 0.26)),
            WwmrMode::Off => None,
        }
    }
}

fn wallhole_layer_uv_scale(half_width: f32, half_height: f32) -> [f32; 2] {
    [0.5 / half_width, -0.5 / half_height]
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BloomPrefilterUniforms {
    threshold: f32,
    knee: f32,
    clamp: f32,
    _padding: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BloomBlurUniforms {
    offset: [f32; 2],
    _padding: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostBloomUniforms {
    scale: [f32; 3],
    enabled: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightInstance {
    center: [f32; 2],
    outer: f32,
    inner: f32,
    color: [f32; 4],
    direction: [f32; 2],
    angles: [f32; 2],
    falloff: f32,
    _padding: f32,
}

impl LightInstance {
    const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32,
            2 => Float32,
            3 => Float32x4,
            4 => Float32x2,
            5 => Float32x2,
            6 => Float32,
        ],
    };

    fn new(light: &PointLight) -> Self {
        Self {
            center: light.center,
            outer: light.outer_radius,
            inner: light.inner_radius,
            color: light.color,
            direction: light.direction,
            angles: [light.inner_angle, light.outer_angle],
            falloff: light.falloff,
            _padding: 0.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct WallHoleInstance {
    center: [f32; 2],
    axis_x: [f32; 2],
    axis_y: [f32; 2],
    uv: [f32; 4],
    tint: [f32; 4],
    top: [f32; 4],
    ground: [f32; 4],
    hole_center: [f32; 2],
    _padding: [f32; 2],
}

impl WallHoleInstance {
    const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x2,
            2 => Float32x2,
            3 => Float32x4,
            4 => Float32x4,
            5 => Float32x4,
            6 => Float32x4,
            7 => Float32x2,
        ],
    };

    fn new(hole: &crate::scene::WallHole) -> Self {
        let instance = &hole.instance;
        Self {
            center: instance.center,
            axis_x: instance.axis_x,
            axis_y: instance.axis_y,
            uv: instance.uv,
            tint: hole.tint,
            top: hole.top,
            ground: hole.ground,
            hole_center: hole.center,
            _padding: [0.0, 0.0],
        }
    }
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        target_format: wgpu::TextureFormat,
    ) -> Self {
        let atlas = mip_texture(
            device,
            queue,
            "sprite atlas",
            scene.atlas_width,
            scene.atlas_height,
            &scene.atlas_pixels,
        );
        let atlas_view = atlas.create_view(&Default::default());
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("map uniforms"),
            size: std::mem::size_of::<Uniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let light_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("light uniforms"),
            size: std::mem::size_of::<LightUniform>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let volume_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("volume light uniforms"),
            size: std::mem::size_of::<LightUniform>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let make_samplers = |address| {
            [false, true].map(|pixel| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    mag_filter: wgpu::FilterMode::Nearest,
                    min_filter: if pixel {
                        wgpu::FilterMode::Nearest
                    } else {
                        wgpu::FilterMode::Linear
                    },
                    mipmap_filter: if pixel {
                        wgpu::MipmapFilterMode::Nearest
                    } else {
                        wgpu::MipmapFilterMode::Linear
                    },
                    address_mode_u: address,
                    address_mode_v: address,
                    ..Default::default()
                })
            })
        };
        let bind = |view: &wgpu::TextureView, samplers: &[wgpu::Sampler; 2]| {
            samplers.each_ref().map(|sampler| {
                map_binding(device, &bind_group_layout, &uniform_buffer, view, sampler)
            })
        };
        let [bind_group, bind_group_pixel] =
            bind(&atlas_view, &make_samplers(wgpu::AddressMode::ClampToEdge));
        let repeat_samplers = make_samplers(wgpu::AddressMode::Repeat);
        let mut tiled_bindings = Vec::new();
        let mut tiles = std::collections::HashMap::new();
        let mut upload_sprites = |label, instances: &[Instance]| {
            SpriteBatch::upload(device, label, instances, |uv| {
                let rect = atlas_rect(uv, scene.atlas_width, scene.atlas_height);
                *tiles.entry(rect).or_insert_with(|| {
                    let [x, y, width, height] = rect;
                    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
                    for row in y..y + height {
                        let offset = ((row * scene.atlas_width + x) * 4) as usize;
                        pixels.extend_from_slice(
                            &scene.atlas_pixels[offset..offset + width as usize * 4],
                        );
                    }
                    let tile = mip_texture(device, queue, "tiled sprite", width, height, &pixels);
                    let index = tiled_bindings.len();
                    tiled_bindings.push(bind(
                        &tile.create_view(&Default::default()),
                        &repeat_samplers,
                    ));
                    index
                })
            })
        };
        let visibility_words = scene.types.len().div_ceil(32).max(1);
        let visibility_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("type visibility bits"),
            size: (visibility_words * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let visibility_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("type visibility layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let visibility_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("type visibility bind group"),
            layout: &visibility_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: visibility_buffer.as_entire_binding(),
            }],
        });

        let max_object_id = scene
            .objects
            .iter()
            .map(|object| object.id)
            .max()
            .unwrap_or(0);
        let object_words = ((max_object_id as usize + 1).div_ceil(32)).max(1);
        let object_visibility_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("object visibility bits"),
            size: (object_words * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let object_visibility_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("object visibility layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let object_visibility_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("object visibility bind group"),
            layout: &object_visibility_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: object_visibility_buffer.as_entire_binding(),
            }],
        });

        let host_synced_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("host synced overlay layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
        let host_synced_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("host synced overlay shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("host_synced.wgsl").into()),
        });
        let host_synced_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("host synced overlay pipeline layout"),
                bind_group_layouts: &[Some(&host_synced_layout)],
                immediate_size: 0,
            });
        let host_synced_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("host synced overlay pipeline"),
            layout: Some(&host_synced_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &host_synced_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(OutlineVertex::LAYOUT)],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &host_synced_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SCENE_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let host_synced_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("host synced overlay bind group"),
            layout: &host_synced_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: object_visibility_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: visibility_buffer.as_entire_binding(),
                },
            ],
        });
        let host_synced_vertices = host_synced_vertices(&scene.host_synced);
        let host_synced = (!host_synced_vertices.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("host synced overlay vertices"),
                contents: bytemuck::cast_slice(&host_synced_vertices),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });

        let light_map_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("light map layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let light_pass_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("light pass layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("map shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("map.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("map pipeline layout"),
            bind_group_layouts: &[
                Some(&bind_group_layout),
                Some(&light_map_layout),
                Some(&visibility_layout),
                Some(&object_visibility_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = create_map_pipeline(
            device,
            &pipeline_layout,
            &shader,
            SCENE_FORMAT,
            wgpu::BlendState::ALPHA_BLENDING,
        );
        let liquid_pipeline = create_map_pipeline(
            device,
            &pipeline_layout,
            &shader,
            SCENE_FORMAT,
            wgpu::BlendState::REPLACE,
        );

        let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("liquid blit layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let liquid_texture_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("liquid textures layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let (liquid_shader_pipeline, liquid_texture_bind_group, liquid_texture) =
            if let Some(liquids) = &scene.liquid_textures {
                let liquid_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("liquid shader"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("liquid.wgsl").into()),
                });
                let liquid_shader_layout =
                    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("liquid shader pipeline layout"),
                        bind_group_layouts: &[
                            Some(&bind_group_layout),
                            Some(&light_map_layout),
                            Some(&liquid_texture_layout),
                        ],
                        immediate_size: 0,
                    });
                let pipeline = create_map_pipeline(
                    device,
                    &liquid_shader_layout,
                    &liquid_shader,
                    SCENE_FORMAT,
                    wgpu::BlendState::REPLACE,
                );
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("liquid texture array"),
                    size: wgpu::Extent3d {
                        width: 256,
                        height: 256,
                        depth_or_array_layers: 10,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                for (layer, source) in liquids
                    .layers
                    .iter()
                    .chain(std::iter::once(&liquids.mask))
                    .enumerate()
                {
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d {
                                x: 0,
                                y: 0,
                                z: layer as u32,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &source.pixels,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(256 * 4),
                            rows_per_image: Some(256),
                        },
                        wgpu::Extent3d {
                            width: 256,
                            height: 256,
                            depth_or_array_layers: 1,
                        },
                    );
                }
                let view = texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                });
                let repeat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("liquid repeat sampler"),
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                    address_mode_u: wgpu::AddressMode::Repeat,
                    address_mode_v: wgpu::AddressMode::Repeat,
                    address_mode_w: wgpu::AddressMode::Repeat,
                    ..Default::default()
                });
                let mirror_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("liquid mirror sampler"),
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                    address_mode_u: wgpu::AddressMode::MirrorRepeat,
                    address_mode_v: wgpu::AddressMode::MirrorRepeat,
                    address_mode_w: wgpu::AddressMode::MirrorRepeat,
                    ..Default::default()
                });
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("liquid textures bind group"),
                    layout: &liquid_texture_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&repeat_sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&mirror_sampler),
                        },
                    ],
                });
                (Some(pipeline), Some(bind_group), Some(texture))
            } else {
                (None, None, None)
            };

        let blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("liquid blit shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
        });
        let blit_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("liquid blit pipeline layout"),
            bind_group_layouts: &[Some(&blit_layout)],
            immediate_size: 0,
        });
        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("liquid blit pipeline"),
            layout: Some(&blit_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &blit_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &blit_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SCENE_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let light_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("light shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("light.wgsl").into()),
        });
        let light_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("light pipeline layout"),
                bind_group_layouts: &[Some(&light_pass_layout)],
                immediate_size: 0,
            });
        let light_pipeline = create_light_pipeline(
            device,
            &light_pipeline_layout,
            &light_shader,
            SCENE_FORMAT,
            true,
        );
        let volume_pipeline = create_light_pipeline(
            device,
            &light_pipeline_layout,
            &light_shader,
            SCENE_FORMAT,
            true,
        );

        let wallhole_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wallhole layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let wwmr_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wwmr layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let wwmr_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wwmr shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("wwmr.wgsl").into()),
        });
        let wwmr_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wwmr pipeline layout"),
            bind_group_layouts: &[Some(&wwmr_layout)],
            immediate_size: 0,
        });
        let wwmr_pipeline = create_light_pipeline(
            device,
            &wwmr_pipeline_layout,
            &wwmr_shader,
            SCENE_FORMAT,
            false,
        );
        let wwmr_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wwmr uniforms"),
            size: std::mem::size_of::<WwmrUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (wwmr_bind_group, wwmr_texture, wwmr_origins, wwmr_inv_size, wwmr_color) =
            if let Some(wwmr) = &scene.wwmr {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("wwmr cookie"),
                    size: wgpu::Extent3d {
                        width: wwmr.width,
                        height: wwmr.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &wwmr.pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(wwmr.width * 4),
                        rows_per_image: Some(wwmr.height),
                    },
                    wgpu::Extent3d {
                        width: wwmr.width,
                        height: wwmr.height,
                        depth_or_array_layers: 1,
                    },
                );
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("wwmr sampler"),
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                    address_mode_u: wgpu::AddressMode::MirrorRepeat,
                    address_mode_v: wgpu::AddressMode::MirrorRepeat,
                    address_mode_w: wgpu::AddressMode::MirrorRepeat,
                    ..Default::default()
                });
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("wwmr bind group"),
                    layout: &wwmr_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wwmr_uniform.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&sampler),
                        },
                    ],
                });
                (
                    Some(bind_group),
                    Some(texture),
                    WwmrOrigins {
                        native: wwmr.origin,
                        per_point: wwmr.per_point_origin,
                    },
                    wwmr.inv_size,
                    wwmr.color,
                )
            } else {
                (None, None, WwmrOrigins::default(), [0.0; 2], [0.0; 3])
            };

        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let post_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post uniforms"),
            size: std::mem::size_of::<PostUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let post_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()),
        });
        let post_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post pipeline layout"),
            bind_group_layouts: &[Some(&post_layout)],
            immediate_size: 0,
        });
        let post_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("post pipeline"),
            layout: Some(&post_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &post_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let light_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("light sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let white_light_bind_group =
            create_white_light(device, queue, &light_map_layout, &light_sampler);

        let (lighting_available, light_bind_group, volume_bind_group, falloff_texture, ambient) =
            if let Some(lighting) = &scene.lighting {
                let falloff = create_falloff(device, queue, lighting);
                let falloff_view = falloff.create_view(&wgpu::TextureViewDescriptor::default());
                let light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("light bind group"),
                    layout: &light_pass_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: light_uniform_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&falloff_view),
                        },
                    ],
                });
                let volume_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("volume light bind group"),
                    layout: &light_pass_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: volume_uniform_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&falloff_view),
                        },
                    ],
                });
                (
                    true,
                    Some(light_bind_group),
                    Some(volume_bind_group),
                    Some(falloff),
                    wgpu::Color {
                        r: f64::from(lighting.ambient[0]),
                        g: f64::from(lighting.ambient[1]),
                        b: f64::from(lighting.ambient[2]),
                        a: 1.0,
                    },
                )
            } else {
                (
                    false,
                    None,
                    None,
                    None,
                    wgpu::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0,
                    },
                )
            };

        let light_instances = scene.lighting.as_ref().and_then(|lighting| {
            upload_light_instances(device, "light instances", &lighting.points)
        });
        let light_count = scene
            .lighting
            .as_ref()
            .map_or(0, |lighting| lighting.points.len() as u32);
        let volume_instances = scene.lighting.as_ref().and_then(|lighting| {
            upload_light_instances(device, "volume light instances", &lighting.volumes)
        });
        let volume_count = scene
            .lighting
            .as_ref()
            .map_or(0, |lighting| lighting.volumes.len() as u32);

        let bloom_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bloom_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("bloom sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let bloom_prefilter_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom prefilter shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("bloom_prefilter.wgsl").into()),
        });
        let bloom_blur_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom blur shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("bloom_blur.wgsl").into()),
        });
        let bloom_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("bloom pipeline layout"),
                bind_group_layouts: &[Some(&bloom_layout)],
                immediate_size: 0,
            });
        let bloom_prefilter_pipeline = create_fullscreen_pipeline(
            device,
            &bloom_pipeline_layout,
            &bloom_prefilter_shader,
            SCENE_FORMAT,
            "fs_main",
            wgpu::BlendState::REPLACE,
        );
        let bloom_blur_pipeline = create_fullscreen_pipeline(
            device,
            &bloom_pipeline_layout,
            &bloom_blur_shader,
            SCENE_FORMAT,
            "fs_main",
            wgpu::BlendState::REPLACE,
        );
        let mix = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Constant,
            dst_factor: wgpu::BlendFactor::OneMinusConstant,
            operation: wgpu::BlendOperation::Add,
        };
        let bloom_up_pipeline = create_fullscreen_pipeline(
            device,
            &bloom_pipeline_layout,
            &bloom_blur_shader,
            SCENE_FORMAT,
            "fs_upsample",
            wgpu::BlendState {
                color: mix,
                alpha: wgpu::BlendComponent::REPLACE,
            },
        );
        let dummy_bloom_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dummy bloom"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &dummy_bloom_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[0, 0, 0, 0],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let dummy_bloom_view =
            dummy_bloom_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let post_bloom_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post bloom uniforms"),
            size: std::mem::size_of::<PostBloomUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let grading_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("grading sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let (grading_texture, grading_view, grading_size, grading_exposure) =
            if let Some(grading) = &scene.grading {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("grading LUT"),
                    size: wgpu::Extent3d {
                        width: grading.size,
                        height: grading.size,
                        depth_or_array_layers: grading.size,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D3,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &grading.pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(grading.size * 4),
                        rows_per_image: Some(grading.size),
                    },
                    wgpu::Extent3d {
                        width: grading.size,
                        height: grading.size,
                        depth_or_array_layers: grading.size,
                    },
                );
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                (Some(texture), view, grading.size as f32, grading.exposure)
            } else {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("white LUT"),
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D3,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &[255, 255, 255, 255],
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4),
                        rows_per_image: Some(1),
                    },
                    wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                );
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                (None, view, 0.0, 1.0)
            };

        let chunks = scene
            .chunks
            .iter()
            .filter(|chunk| !chunk.instances.is_empty())
            .map(|chunk| ChunkGpu {
                min: chunk.min,
                max: chunk.max,
                buffer: upload_instances(device, "chunk instances", &chunk.instances),
                block_count: chunk.block_count,
                liquid_below_count: chunk.liquid_below_count,
                liquid_above_count: chunk.liquid_above_count,
            })
            .collect();
        let below = upload_sprites("below instances", &scene.below);
        let above = upload_sprites("above instances", &scene.above);
        let backdrop_instance = Instance {
            center: [0.0, 0.0],
            axis_x: [scene.half_width, 0.0],
            axis_y: [0.0, scene.half_height],
            uv: scene.white_uv,
            color: scene.background,
            flags: 0,
            tile_repeat: [1.0, 1.0],
            type_id: 0,
            object_id: 0,
        };
        let backdrop = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("world backdrop"),
            contents: bytemuck::bytes_of(&backdrop_instance),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let backgrounds = upload_sprites("background instances", &scene.backgrounds);
        let wallholes = scene
            .wallholes
            .as_ref()
            .filter(|wallholes| !wallholes.holes.is_empty())
            .map(|wallholes| {
                let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("wallhole shader"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("wallhole.wgsl").into()),
                });
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("wallhole pipeline layout"),
                    bind_group_layouts: &[Some(&bind_group_layout), Some(&wallhole_layout)],
                    immediate_size: 0,
                });
                let viewport_pipeline =
                    create_wallhole_pipeline(device, &layout, &shader, "fs_main");
                let layer_pipeline = create_wallhole_pipeline(device, &layout, &shader, "fs_layer");
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("wallhole ground"),
                    size: wgpu::Extent3d {
                        width: wallholes.ground_width.max(1),
                        height: wallholes.ground_height.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &wallholes.ground_pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(wallholes.ground_width.max(1) * 4),
                        rows_per_image: Some(wallholes.ground_height.max(1)),
                    },
                    wgpu::Extent3d {
                        width: wallholes.ground_width.max(1),
                        height: wallholes.ground_height.max(1),
                        depth_or_array_layers: 1,
                    },
                );
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                let layer_projection =
                    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("wallhole layer projection"),
                        contents: bytemuck::bytes_of(&wallhole_layer_uv_scale(
                            scene.half_width,
                            scene.half_height,
                        )),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                let sky_texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("wallhole sky"),
                    size: wgpu::Extent3d {
                        width: wallholes.sky_width.max(1),
                        height: wallholes.sky_height.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &sky_texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &wallholes.sky_pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(wallholes.sky_width.max(1) * 4),
                        rows_per_image: Some(wallholes.sky_height.max(1)),
                    },
                    wgpu::Extent3d {
                        width: wallholes.sky_width.max(1),
                        height: wallholes.sky_height.max(1),
                        depth_or_array_layers: 1,
                    },
                );
                let sky_view = sky_texture.create_view(&wgpu::TextureViewDescriptor::default());
                let sky_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("wallhole sky sampler"),
                    mag_filter: wgpu::FilterMode::Nearest,
                    min_filter: wgpu::FilterMode::Nearest,
                    mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                    address_mode_u: wgpu::AddressMode::ClampToEdge,
                    address_mode_v: wgpu::AddressMode::ClampToEdge,
                    address_mode_w: wgpu::AddressMode::ClampToEdge,
                    ..Default::default()
                });
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("wallhole bind group"),
                    layout: &wallhole_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: layer_projection.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&sky_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::Sampler(&sky_sampler),
                        },
                    ],
                });
                WallHoleGpu {
                    viewport_pipeline,
                    layer_pipeline,
                    sky_instances: upload_wallhole_instances(
                        device,
                        "wallhole sky instances",
                        &wallholes.holes,
                        WallHoleInstance::new,
                    ),
                    flat_instances: upload_wallhole_instances(
                        device,
                        "flat wallhole instances",
                        &wallholes.holes,
                        WallHole::flat_instance,
                    ),
                    count: wallholes.holes.len() as u32,
                    bind_group,
                    _ground: texture,
                    _sky: sky_texture,
                }
            });
        let has_liquids = scene.chunks.iter().any(|chunk| chunk.liquid_count > 0);
        let export_background = wgpu::Color {
            r: scene.background[0] as f64,
            g: scene.background[1] as f64,
            b: scene.background[2] as f64,
            a: 1.0,
        };
        queue.write_buffer(
            &visibility_buffer,
            0,
            bytemuck::cast_slice(&vec![u32::MAX; visibility_words]),
        );

        let mut renderer = Self {
            device: device.clone(),
            queue: queue.clone(),
            pipeline,
            liquid_pipeline,
            liquid_shader_pipeline,
            liquid_texture_bind_group,
            _liquid_texture: liquid_texture,
            blit_pipeline,
            light_pipeline,
            volume_pipeline,
            wwmr_pipeline,
            wwmr_bind_group,
            wwmr_uniform,
            wwmr_origins,
            wwmr_mode: WwmrMode::Native,
            wwmr_inv_size,
            wwmr_color,
            _wwmr_texture: wwmr_texture,
            post_pipeline,
            post_layout,
            post_uniform,
            post_sampler,
            bloom_settings: scene.bloom,
            bloom_prefilter_pipeline,
            bloom_blur_pipeline,
            bloom_up_pipeline,
            bloom_layout,
            bloom_sampler,
            bloom: None,
            dummy_bloom_view,
            post_bloom_uniform,
            _dummy_bloom_texture: dummy_bloom_texture,
            post_steps: scene.post.posterize_steps,
            post_brightness: scene.post.brightness,
            export_post_steps: scene.post.posterize_steps,
            export_post_brightness: scene.post.brightness,
            grading_size,
            grading_exposure,
            post_enabled: true,
            post_grading: true,
            post_bloom: true,
            post_posterize: true,
            post_bloom_scale: 1.0,
            ambient_base: ambient,
            export_background,
            show_backgrounds: true,
            show_terrain: true,
            show_liquids: true,
            liquid_shading: cu_world_map_core::LiquidShading::Game,
            category_mask: 0b111,
            grading_sampler,
            grading_view,
            _grading_texture: grading_texture,
            scene_target: None,
            bind_group,
            blit_layout,
            light_map_layout,
            sync_trust: scene.pick.sync.as_ref().and_then(|grid| {
                crate::sync_trust::SyncTrustLayer::new(
                    device,
                    grid,
                    scene,
                    &uniform_buffer,
                    SCENE_FORMAT,
                )
            }),
            uniforms: uniform_buffer,
            light_uniform: light_uniform_buffer,
            volume_uniform: volume_uniform_buffer,
            _atlas: atlas,
            tiled_bindings,
            bind_group_pixel,
            pixel_sampler: false,
            _falloff: falloff_texture,
            visibility_buffer,
            visibility_bind_group,
            type_meta: scene.types.clone(),
            search: crate::search::SearchOverlay::new(device, scene, target_format),
            visible_types: Vec::new(),
            visible_objects: Vec::new(),
            object_visibility_buffer,
            object_visibility_bind_group,
            object_meta: scene.objects.clone(),
            client_export: scene.client_export,
            observer_default_hidden: scene.observer_default_hidden,
            pick_index: scene.pick.clone(),
            layers: DEFAULT_LAYERS.to_vec(),
            chunks,
            backdrop,
            backgrounds,
            background_count: scene.backgrounds.len() as u32,
            wallholes,
            wallhole_mode: WallholeMode::Viewport,
            below,
            below_count: scene.below.len() as u32,
            below_wall_splits: scene.below_wall_splits,
            above,
            above_count: scene.above.len() as u32,
            host_synced,
            show_sync_trust: false,
            host_synced_count: scene.host_synced.len() as u32 * 8,
            host_synced_pipeline,
            host_synced_bind_group,
            show_host_synced_overlay: false,
            background: export_background,
            has_liquids,
            liquid_layers: [None, None],
            lighting_available,
            lighting_enabled: lighting_available,
            ambient,
            light_bind_group,
            volume_bind_group,
            light_instances,
            light_count,
            volume_instances,
            volume_count,
            point_lights: scene
                .lighting
                .as_ref()
                .map(|lighting| lighting.points.clone())
                .unwrap_or_default(),
            volume_groups: scene
                .lighting
                .as_ref()
                .map(|l| l.volume_groups.clone())
                .unwrap_or_default(),
            visible_volume_offsets: Vec::new(),
            volume_lights: scene
                .lighting
                .as_ref()
                .map(|lighting| lighting.volumes.clone())
                .unwrap_or_default(),
            light_sampler,
            white_light_bind_group,
            light_map: None,
        };
        renderer.apply(&cu_world_map_core::ViewSettings::default());
        renderer
    }

    pub fn set_lighting(&mut self, enabled: bool) {
        self.lighting_enabled = enabled && self.lighting_available;
        self.search.dirty = true;
    }

    pub fn lighting_available(&self) -> bool {
        self.lighting_available
    }

    pub fn lighting_enabled(&self) -> bool {
        self.lighting_enabled
    }

    pub fn set_post_enabled(&mut self, enabled: bool) {
        self.post_enabled = enabled;
    }

    /// The game's `fullbright` command adds 0.7 to the global ambient light.
    pub fn set_fullbright(&mut self, enabled: bool) {
        self.set_ambient_boost(if enabled { 0.7 } else { 0.0 });
    }

    /// Add a continuous amount of ambient light (0..=1). 0.7 is fullbright.
    pub fn set_ambient_boost(&mut self, boost: f32) {
        let boost = boost.clamp(0.0, 1.0);
        self.ambient = wgpu::Color {
            r: (self.ambient_base.r as f32 + boost).min(1.0) as f64,
            g: (self.ambient_base.g as f32 + boost).min(1.0) as f64,
            b: (self.ambient_base.b as f32 + boost).min(1.0) as f64,
            a: 1.0,
        };
    }

    pub fn apply(&mut self, settings: &cu_world_map_core::ViewSettings) {
        self.background = resolve_background(self.export_background, &settings.background);
        self.set_lighting(settings.lighting == cu_world_map_core::LightingMode::Game);
        self.set_ambient_boost(settings.ambient_boost);
        self.show_backgrounds = settings.background_walls;
        self.show_terrain = settings.terrain;
        self.show_liquids = settings.liquids.enabled;
        self.liquid_shading = settings.liquids.shading;
        self.wallhole_mode = settings.wallhole;
        self.wwmr_mode = settings.wwmr;
        self.show_sync_trust = settings.sync_overlay;
        self.show_host_synced_overlay = settings.host_synced_overlay;
        self.post_enabled = settings.post.enabled;
        self.post_grading = settings.post.color_grading;
        self.post_bloom = settings.post.bloom;
        self.post_posterize = settings.post.posterize;
        self.post_bloom_scale = settings.post.bloom_intensity;
        self.pixel_sampler = settings.minification == cu_world_map_core::Minification::Pixel;
        self.post_steps = settings
            .post
            .posterize_steps
            .map(|steps| steps as f32)
            .unwrap_or(self.export_post_steps);
        self.post_brightness = settings
            .post
            .brightness
            .unwrap_or(self.export_post_brightness);

        let words = crate::visibility::type_bits(settings, &self.type_meta);
        self.queue
            .write_buffer(&self.visibility_buffer, 0, bytemuck::cast_slice(&words));

        let object_words = crate::visibility::object_bits(
            settings,
            &self.object_meta,
            self.observer_default_hidden,
            self.client_export,
        );
        self.queue.write_buffer(
            &self.object_visibility_buffer,
            0,
            bytemuck::cast_slice(&object_words),
        );

        let visible_light = |light: &crate::scene::PointLight| {
            settings.lights
                && (light.type_id == 0 || bit_set(&words, light.type_id))
                && (light.owner_id == 0 || bit_set(&object_words, light.owner_id))
        };
        let point_data: Vec<LightInstance> = self
            .point_lights
            .iter()
            .filter(|light| visible_light(light))
            .map(|light| {
                let mut instance = LightInstance::new(light);
                for channel in &mut instance.color[..3] {
                    *channel *= settings.light_intensity;
                }
                instance
            })
            .collect();
        self.visible_volume_offsets.clear();
        self.visible_volume_offsets.push(0);
        let mut volume_data = Vec::new();
        for light in &self.volume_lights {
            if visible_light(light) {
                let mut instance = LightInstance::new(light);
                for channel in &mut instance.color[..3] {
                    *channel *= settings.light_intensity;
                }
                volume_data.push(instance);
            }
            self.visible_volume_offsets.push(volume_data.len() as u32);
        }
        self.light_count = point_data.len() as u32;
        self.volume_count = volume_data.len() as u32;
        self.visible_types = words;
        self.visible_objects = object_words;
        if let Some(buffer) = &self.light_instances
            && !point_data.is_empty()
        {
            self.queue
                .write_buffer(buffer, 0, bytemuck::cast_slice(&point_data));
        }
        if let Some(buffer) = &self.volume_instances
            && !volume_data.is_empty()
        {
            self.queue
                .write_buffer(buffer, 0, bytemuck::cast_slice(&volume_data));
        }
    }

    /// Bytes of live GPU buffers owned by the renderer, excluding textures and driver allocations.
    pub fn buffer_bytes(&self) -> u64 {
        let fixed = [
            &self.uniforms,
            &self.wwmr_uniform,
            &self.light_uniform,
            &self.volume_uniform,
            &self.post_uniform,
            &self.post_bloom_uniform,
            &self.visibility_buffer,
            &self.object_visibility_buffer,
            &self.backdrop,
        ];
        let optional = [
            &self.backgrounds.buffer,
            &self.below.buffer,
            &self.above.buffer,
            &self.host_synced,
            &self.light_instances,
            &self.volume_instances,
        ];
        fixed
            .into_iter()
            .chain(optional.into_iter().filter_map(Option::as_ref))
            .chain(self.chunks.iter().filter_map(|chunk| chunk.buffer.as_ref()))
            .map(wgpu::Buffer::size)
            .sum::<u64>()
            + self
                .wallholes
                .as_ref()
                .map_or(0, |w| w.sky_instances.size() + w.flat_instances.size())
            + self.bloom.as_ref().map_or(0, |b| {
                b.prefilter_uniform.size()
                    + (b.levels.len() - 1) as u64
                        * 2
                        * std::mem::size_of::<BloomBlurUniforms>() as u64
            })
            + self.search.buffer_bytes()
            + self.sync_trust.as_ref().map_or(0, |s| s.buffer_bytes())
    }

    pub fn set_search_types(&mut self, keys: &[String]) -> bool {
        self.search.set_types(keys, &self.type_meta)
    }

    pub fn pick(
        &self,
        world_x: f32,
        world_y: f32,
        settings: &cu_world_map_core::ViewSettings,
    ) -> crate::pick::PickResult {
        let visible_types = crate::visibility::type_bits(settings, &self.type_meta);
        let visible_objects = crate::visibility::object_bits(
            settings,
            &self.object_meta,
            self.observer_default_hidden,
            self.client_export,
        );
        self.pick_index.pick_layers(
            world_x,
            world_y,
            Some((&visible_types, &visible_objects)),
            settings.sync_overlay,
            usize::MAX,
        )
    }

    /// Pick against the visibility masks already uploaded for the displayed scene.
    pub fn pick_displayed(
        &self,
        world: [f32; 2],
        include_objects: bool,
        max_hits: usize,
    ) -> crate::pick::PickResult {
        let visibility = include_objects.then_some((
            self.visible_types.as_slice(),
            self.visible_objects.as_slice(),
        ));
        self.pick_index.pick_layers(
            world[0],
            world[1],
            visibility,
            self.show_sync_trust,
            max_hits,
        )
    }

    pub fn set_layers(&mut self, world: bool, player: bool, scene: bool) {
        self.search.dirty = true;
        self.category_mask = u32::from(world) | (u32::from(player) << 1) | (u32::from(scene) << 2);
    }

    fn atlas_bind_group(&self) -> &wgpu::BindGroup {
        if self.pixel_sampler {
            &self.bind_group_pixel
        } else {
            &self.bind_group
        }
    }

    fn draw_sprites(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        batch: &SpriteBatch,
        range: std::ops::Range<u32>,
    ) {
        let Some(buffer) = &batch.buffer else {
            return;
        };
        if range.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, buffer.slice(..));
        for (run, tile) in &batch.runs {
            let start = run.start.max(range.start);
            let end = run.end.min(range.end);
            if start >= end {
                continue;
            }
            let binding = tile.map_or_else(
                || self.atlas_bind_group(),
                |id| &self.tiled_bindings[id][usize::from(self.pixel_sampler)],
            );
            pass.set_bind_group(0, binding, &[]);
            pass.draw(0..6, start..end);
        }
        pass.set_bind_group(0, self.atlas_bind_group(), &[]);
    }

    fn bind_map(&self, pass: &mut wgpu::RenderPass<'_>, light_group: &wgpu::BindGroup) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, self.atlas_bind_group(), &[]);
        pass.set_bind_group(1, light_group, &[]);
        pass.set_bind_group(2, &self.visibility_bind_group, &[]);
        pass.set_bind_group(3, &self.object_visibility_bind_group, &[]);
    }

    fn draw_with_volumes(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        stage: crate::scene::VolumeStage,
        range: std::ops::Range<u32>,
        light_group: &wgpu::BindGroup,
        lighting: bool,
        mut draw: impl FnMut(&mut wgpu::RenderPass<'_>, std::ops::Range<u32>),
    ) {
        let mut start = range.start;
        if lighting && self.volume_count > 0 {
            for group in self
                .volume_groups
                .iter()
                .filter(|group| group.stage == stage)
            {
                let end = group.sprite_offset;
                draw(pass, start..end);
                let offsets = &self.visible_volume_offsets;
                let lights =
                    offsets[group.lights.start as usize]..offsets[group.lights.end as usize];
                if !lights.is_empty() {
                    self.draw_volume_lights(pass, lights);
                    self.bind_map(pass, light_group);
                }
                start = end;
            }
        }
        draw(pass, start..range.end);
    }
    fn draw_layer(
        &self,
        layer: MapLayer,
        pass: &mut wgpu::RenderPass<'_>,
        visible: &[&ChunkGpu],
        light_group: &wgpu::BindGroup,
        lighting: bool,
    ) {
        use crate::scene::VolumeStage;
        let sprites = |pass: &mut wgpu::RenderPass<'_>,
                       stage,
                       batch: &SpriteBatch,
                       range: std::ops::Range<u32>,
                       show| {
            self.draw_with_volumes(pass, stage, range, light_group, lighting, |pass, r| {
                if show {
                    self.draw_sprites(pass, batch, r);
                }
            });
        };
        match layer {
            MapLayer::Background => {
                self.bind_map(pass, light_group);
                pass.set_vertex_buffer(0, self.backdrop.slice(..));
                pass.draw(0..6, 0..1);
                sprites(
                    pass,
                    VolumeStage::BeforeBackgrounds,
                    &self.below,
                    0..self.below_wall_splits[0],
                    true,
                );
            }
            MapLayer::ChunkBackgrounds => {
                sprites(
                    pass,
                    VolumeStage::Backgrounds,
                    &self.backgrounds,
                    0..self.background_count,
                    self.show_backgrounds,
                );
                sprites(
                    pass,
                    VolumeStage::BeforeHoles,
                    &self.below,
                    self.below_wall_splits[0]..self.below_wall_splits[1],
                    true,
                );
            }
            MapLayer::Wallhole => {
                let Some(wallholes) = &self.wallholes else {
                    return;
                };
                self.draw_with_volumes(
                    pass,
                    VolumeStage::Holes,
                    0..wallholes.count,
                    light_group,
                    lighting,
                    |pass, range| {
                        if range.is_empty() {
                            return;
                        }
                        let pipeline = match self.wallhole_mode {
                            WallholeMode::Viewport => &wallholes.viewport_pipeline,
                            WallholeMode::Layer => &wallholes.layer_pipeline,
                            WallholeMode::Flat => {
                                self.bind_map(pass, light_group);
                                draw_buffer(pass, Some(&wallholes.flat_instances), range);
                                return;
                            }
                        };
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(0, self.atlas_bind_group(), &[]);
                        pass.set_bind_group(1, &wallholes.bind_group, &[]);
                        draw_buffer(pass, Some(&wallholes.sky_instances), range);
                        self.bind_map(pass, light_group);
                    },
                );
            }
            MapLayer::BelowObjects => {
                sprites(
                    pass,
                    VolumeStage::Below,
                    &self.below,
                    self.below_wall_splits[1]..self.below_count,
                    true,
                );
            }
            MapLayer::LiquidBelow => {
                if self.show_liquids {
                    self.blit_liquids(pass, light_group, 0);
                }
            }
            MapLayer::Terrain => {
                self.draw_with_volumes(
                    pass,
                    VolumeStage::AfterLowerLiquids,
                    0..0,
                    light_group,
                    lighting,
                    |_, _| {},
                );
                if self.show_terrain {
                    draw_chunk_blocks(pass, visible);
                }
            }
            MapLayer::LiquidAbove => {
                self.draw_with_volumes(
                    pass,
                    VolumeStage::BeforeUpperLiquids,
                    0..0,
                    light_group,
                    lighting,
                    |_, _| {},
                );
                if self.show_liquids {
                    self.blit_liquids(pass, light_group, 1);
                }
            }
            MapLayer::AboveObjects => {
                sprites(
                    pass,
                    VolumeStage::Above,
                    &self.above,
                    0..self.above_count,
                    true,
                );
            }
            MapLayer::SyncTrust => {
                if self.show_sync_trust
                    && let Some(layer) = &self.sync_trust
                {
                    layer.draw(pass);
                }
            }
            MapLayer::HostSyncedOverlay => {
                if self.show_host_synced_overlay
                    && self.host_synced_count > 0
                    && let Some(buffer) = &self.host_synced
                {
                    pass.set_pipeline(&self.host_synced_pipeline);
                    pass.set_bind_group(0, &self.host_synced_bind_group, &[]);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..self.host_synced_count, 0..1);
                }
            }
        }
    }

    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        camera: &ViewCamera,
    ) {
        self.draw_region(encoder, view, camera, camera, false);
    }

    pub fn bloom_enabled(&self) -> bool {
        self.post_enabled
            && self.post_bloom
            && self.post_bloom_scale > 0.
            && self.bloom_settings.is_some()
    }

    /// Use a single light-map coordinate system for every full-layer tile. The overlapping tile includes the bloom filter footprint.
    pub fn draw_full_tile(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        tile: &ViewCamera,
        whole_layer: &ViewCamera,
    ) {
        self.draw_region(encoder, view, tile, whole_layer, true);
    }

    fn draw_region(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        camera: &ViewCamera,
        light_camera: &ViewCamera,
        full_export: bool,
    ) {
        let width = camera.viewport[0].max(0.0).round() as u32;
        let height = camera.viewport[1].max(0.0).round() as u32;
        if width == 0 || height == 0 {
            return;
        }
        let bloom_enabled = self.bloom_enabled();
        if bloom_enabled {
            // The last partial export tile must use the same sampling grid as the first.
            let alignment = if full_export {
                light_camera
                    .viewport
                    .map(|n| (n as u32).trailing_zeros())
                    .into_iter()
                    .min()
                    .unwrap()
            } else {
                4
            };
            let levels = alignment.clamp(1, crate::export::BLOOM_LEVELS);
            self.ensure_bloom(width, height, levels);
        }
        self.search.update(
            &self.device,
            &self.visible_types,
            &self.visible_objects,
            self.category_mask,
            self.show_backgrounds,
            self.lighting_enabled && (self.light_count > 0 || self.volume_count > 0),
        );
        self.ensure_scene_target(width, height);

        let lighting = self.lighting_available && self.lighting_enabled;
        if self.has_liquids {
            self.ensure_liquid_layers(width, height);
        }
        if lighting {
            self.ensure_light_map(light_camera);
            self.render_light_map(encoder);
        }

        let light_rect = if lighting {
            self.light_map
                .as_ref()
                .map_or([0.0, 0.0, 1.0, 1.0], |map| map.world_rect)
        } else {
            [0.0, 0.0, 1.0, 1.0]
        };
        self.queue.write_buffer(
            &self.uniforms,
            0,
            bytemuck::bytes_of(&Uniforms {
                view: view_matrix(camera),
                light_rect,
                params: [
                    if lighting { 1.0 } else { 0.0 },
                    // Game reference view: 1920x1080 with pixelate at 3x renders 640x360
                    // pixels over 80x45 world units. The map has no single camera, so
                    // screen-space liquid noise is tiled over 80x45 world units.
                    80.0,
                    45.0,
                    self.category_mask as f32,
                ],
            }),
        );
        if lighting && self.volume_count > 0 {
            self.queue.write_buffer(
                &self.volume_uniform,
                0,
                bytemuck::bytes_of(&LightUniform {
                    view: view_matrix(camera),
                }),
            );
        }

        let visible = self.visible_chunks(camera);
        let light_group = if lighting {
            self.light_map
                .as_ref()
                .map_or(&self.white_light_bind_group, |map| &map.bind_group)
        } else {
            &self.white_light_bind_group
        };

        if self.has_liquids && self.show_liquids {
            self.draw_liquid_layer(encoder, &visible, light_group, 0);
            self.draw_liquid_layer(encoder, &visible, light_group, 1);
        }

        let scene_view = &self
            .scene_target
            .as_ref()
            .expect("scene target is created above")
            .view;
        let attachment = Some(wgpu::RenderPassColorAttachment {
            view: scene_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(self.background),
                store: wgpu::StoreOp::Store,
            },
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("map pass"),
            color_attachments: &[attachment],
            ..Default::default()
        });
        for layer in &self.layers {
            self.draw_layer(*layer, &mut pass, &visible, light_group, lighting);
        }
        drop(pass);

        let scene_view = &self
            .scene_target
            .as_ref()
            .expect("scene target is created above")
            .view;
        if bloom_enabled {
            self.render_bloom(encoder, scene_view);
        }

        self.queue.write_buffer(
            &self.post_uniform,
            0,
            bytemuck::bytes_of(&PostUniforms {
                steps: if self.post_enabled && self.post_posterize {
                    self.post_steps
                } else {
                    0.0
                },
                brightness: self.post_brightness,
                exposure: self.grading_exposure,
                lut_size: if self.post_enabled && self.post_grading {
                    self.grading_size
                } else {
                    0.0
                },
            }),
        );
        let (bloom_scale, bloom_enabled) =
            if bloom_enabled && let Some(settings) = &self.bloom_settings {
                (
                    [
                        settings.intensity * settings.tint[0] * self.post_bloom_scale,
                        settings.intensity * settings.tint[1] * self.post_bloom_scale,
                        settings.intensity * settings.tint[2] * self.post_bloom_scale,
                    ],
                    1.0,
                )
            } else {
                ([0.0, 0.0, 0.0], 0.0)
            };
        self.queue.write_buffer(
            &self.post_bloom_uniform,
            0,
            bytemuck::bytes_of(&PostBloomUniforms {
                scale: bloom_scale,
                enabled: bloom_enabled,
            }),
        );
        let bloom_view = self
            .bloom
            .as_ref()
            .map_or(&self.dummy_bloom_view, |bloom| &bloom.levels[0].view);
        let post_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post bind group"),
            layout: &self.post_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.post_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(scene_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.post_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.grading_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.grading_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(bloom_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::Sampler(&self.bloom_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: self.post_bloom_uniform.as_entire_binding(),
                },
            ],
        });
        let post_attachment = Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        });
        let mut post_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("post pass"),
            color_attachments: &[post_attachment],
            ..Default::default()
        });
        post_pass.set_pipeline(&self.post_pipeline);
        post_pass.set_bind_group(0, &post_bind_group, &[]);
        post_pass.draw(0..3, 0..1);
        self.search.draw(&mut post_pass, &self.queue, camera);
    }

    fn bloom_binding(&self, uniform: &wgpu::Buffer, view: &wgpu::TextureView) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom input"),
            layout: &self.bloom_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.bloom_sampler),
                },
            ],
        })
    }

    fn ensure_bloom(&mut self, width: u32, height: u32, levels: u32) {
        let settings = self.bloom_settings.unwrap();
        let count = levels
            .min(settings.iterations)
            .min(width.min(height).ilog2().max(1));
        if self
            .bloom
            .as_ref()
            .is_some_and(|b| (b.width, b.height, b.levels.len()) == (width, height, count as usize))
        {
            return;
        }
        let uniform = |data: &[u8]| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("bloom parameters"),
                    contents: data,
                    usage: wgpu::BufferUsages::UNIFORM,
                })
        };
        let prefilter_uniform = uniform(bytemuck::bytes_of(&BloomPrefilterUniforms {
            threshold: settings.threshold,
            knee: settings.knee,
            clamp: settings.clamp,
            _padding: 0.,
        }));
        let mut pyramid: Vec<BloomLevel> = Vec::new();
        for level in 1..=count {
            let (w, h) = ((width >> level).max(1), (height >> level).max(1));
            let view = || {
                self.device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("bloom level"),
                        size: wgpu::Extent3d {
                            width: w,
                            height: h,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: SCENE_FORMAT,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING
                            | wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            let output = view();
            let blur = pyramid.last().map(|previous| {
                let step = |offset| {
                    uniform(bytemuck::bytes_of(&BloomBlurUniforms {
                        offset,
                        _padding: [0.; 2],
                    }))
                };
                let scratch = view();
                let x = step([1. / w as f32, 0.]);
                let y = step([0., 1. / h as f32]);
                BloomBlur {
                    horizontal: self.bloom_binding(&x, &previous.view),
                    vertical: self.bloom_binding(&y, &scratch),
                    upsample: self.bloom_binding(&x, &output),
                    scratch,
                }
            });
            pyramid.push(BloomLevel { view: output, blur });
        }
        self.bloom = Some(BloomGpu {
            width,
            height,
            levels: pyramid,
            prefilter_uniform,
        });
    }

    fn render_bloom(&self, encoder: &mut wgpu::CommandEncoder, scene_view: &wgpu::TextureView) {
        let Some(bloom) = &self.bloom else {
            return;
        };
        let scatter = f64::from(self.bloom_settings.unwrap().scatter);
        let mut draw = |view: &wgpu::TextureView,
                        pipeline: &wgpu::RenderPipeline,
                        group: &wgpu::BindGroup,
                        merge: bool| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if merge {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            if merge {
                pass.set_blend_constant(wgpu::Color {
                    r: scatter,
                    g: scatter,
                    b: scatter,
                    a: 1.,
                });
            }
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        };
        draw(
            &bloom.levels[0].view,
            &self.bloom_prefilter_pipeline,
            &self.bloom_binding(&bloom.prefilter_uniform, scene_view),
            false,
        );
        for level in &bloom.levels[1..] {
            let blur = level.blur.as_ref().unwrap();
            draw(
                &blur.scratch,
                &self.bloom_blur_pipeline,
                &blur.horizontal,
                false,
            );
            draw(
                &level.view,
                &self.bloom_blur_pipeline,
                &blur.vertical,
                false,
            );
        }
        for pair in bloom.levels.windows(2).rev() {
            draw(
                &pair[0].view,
                &self.bloom_up_pipeline,
                &pair[1].blur.as_ref().unwrap().upsample,
                true,
            );
        }
    }

    fn ensure_scene_target(&mut self, width: u32, height: u32) {
        if self
            .scene_target
            .as_ref()
            .is_some_and(|target| target.width == width && target.height == height)
        {
            return;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("scene target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SCENE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.scene_target = Some(SceneTarget {
            width,
            height,
            _texture: texture,
            view,
        });
    }

    fn ensure_liquid_layers(&mut self, width: u32, height: u32) {
        if self.liquid_layers.iter().all(|layer| {
            layer
                .as_ref()
                .is_some_and(|layer| layer.width == width && layer.height == height)
        }) {
            return;
        }
        let mut layers = [None, None];
        for slot in &mut layers {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("liquid layer"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SCENE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("liquid layer sampler"),
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                ..Default::default()
            });
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("liquid layer bind group"),
                layout: &self.blit_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            });
            *slot = Some(LiquidLayer {
                width,
                height,
                _texture: texture,
                view,
                bind_group,
            });
        }
        self.liquid_layers = layers;
    }

    fn ensure_light_map(&mut self, camera: &ViewCamera) {
        let rect = camera.visible_rect();
        let world_width = (rect[2] - rect[0]).max(1e-3);
        let world_height = (rect[3] - rect[1]).max(1e-3);
        let scale = LIGHT_PPU
            .min(MAX_LIGHT_MAP as f32 / world_width)
            .min(MAX_LIGHT_MAP as f32 / world_height);
        let width = ((world_width * scale).ceil() as u32).max(1);
        let height = ((world_height * scale).ceil() as u32).max(1);
        let light_camera = ViewCamera::new(
            [(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5],
            width as f32 / world_width,
            [width as f32, height as f32],
        );

        if let Some(map) = &mut self.light_map
            && map.width == width
            && map.height == height
        {
            map.world_rect = rect;
            map.camera = light_camera;
            return;
        }

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("light map"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("light map bind group"),
            layout: &self.light_map_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.light_sampler),
                },
            ],
        });
        self.light_map = Some(LightMapGpu {
            width,
            height,
            world_rect: rect,
            camera: light_camera,
            _texture: texture,
            view,
            bind_group,
        });
    }

    fn render_light_map(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(map) = &self.light_map else {
            return;
        };
        let (Some(bind_group), Some(light_instances)) = (
            self.light_bind_group.as_ref(),
            self.light_instances.as_ref(),
        ) else {
            return;
        };
        self.queue.write_buffer(
            &self.light_uniform,
            0,
            bytemuck::bytes_of(&LightUniform {
                view: view_matrix(&map.camera),
            }),
        );
        let attachment = Some(wgpu::RenderPassColorAttachment {
            view: &map.view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(self.ambient),
                store: wgpu::StoreOp::Store,
            },
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("light map pass"),
            color_attachments: &[attachment],
            ..Default::default()
        });
        if self.light_count > 0 {
            pass.set_pipeline(&self.light_pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.set_vertex_buffer(0, light_instances.slice(..));
            pass.draw(0..6, 0..self.light_count);
        }
        if let Some(wwmr_bind_group) = &self.wwmr_bind_group
            && let Some((origin, scale)) = self.wwmr_origins.mapping(self.wwmr_mode)
        {
            self.queue.write_buffer(
                &self.wwmr_uniform,
                0,
                bytemuck::bytes_of(&WwmrUniforms {
                    light_rect: map.world_rect,
                    origin,
                    scale,
                    _padding: 0.0,
                    inv_size: [self.wwmr_inv_size[0], self.wwmr_inv_size[1], 0.0, 0.0],
                    color: [
                        self.wwmr_color[0],
                        self.wwmr_color[1],
                        self.wwmr_color[2],
                        1.0,
                    ],
                }),
            );
            pass.set_pipeline(&self.wwmr_pipeline);
            pass.set_bind_group(0, wwmr_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn draw_liquid_layer(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        chunks: &[&ChunkGpu],
        light_group: &wgpu::BindGroup,
        layer_index: usize,
    ) {
        let Some(layer) = &self.liquid_layers[layer_index] else {
            return;
        };
        let attachment = Some(wgpu::RenderPassColorAttachment {
            view: &layer.view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("liquid pass"),
            color_attachments: &[attachment],
            ..Default::default()
        });
        if self.liquid_shading == cu_world_map_core::LiquidShading::Game
            && let (Some(pipeline), Some(textures)) = (
                &self.liquid_shader_pipeline,
                &self.liquid_texture_bind_group,
            )
        {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, self.atlas_bind_group(), &[]);
            pass.set_bind_group(1, light_group, &[]);
            pass.set_bind_group(2, textures, &[]);
        } else {
            pass.set_pipeline(&self.liquid_pipeline);
            pass.set_bind_group(0, self.atlas_bind_group(), &[]);
            pass.set_bind_group(1, light_group, &[]);
            pass.set_bind_group(2, &self.visibility_bind_group, &[]);
            pass.set_bind_group(3, &self.object_visibility_bind_group, &[]);
        }
        draw_chunk_liquids(&mut pass, chunks, layer_index);
    }

    fn blit_liquids(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        light_group: &wgpu::BindGroup,
        layer_index: usize,
    ) {
        let Some(layer) = &self.liquid_layers[layer_index] else {
            return;
        };
        pass.set_pipeline(&self.blit_pipeline);
        pass.set_bind_group(0, &layer.bind_group, &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, self.atlas_bind_group(), &[]);
        pass.set_bind_group(1, light_group, &[]);
        pass.set_bind_group(2, &self.visibility_bind_group, &[]);
        pass.set_bind_group(3, &self.object_visibility_bind_group, &[]);
    }

    fn draw_volume_lights(&self, pass: &mut wgpu::RenderPass<'_>, range: std::ops::Range<u32>) {
        let (Some(bind_group), Some(instances)) = (
            self.volume_bind_group.as_ref(),
            self.volume_instances.as_ref(),
        ) else {
            return;
        };
        pass.set_pipeline(&self.volume_pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_vertex_buffer(0, instances.slice(..));
        pass.draw(0..6, range);
    }

    fn visible_chunks(&self, camera: &ViewCamera) -> Vec<&ChunkGpu> {
        let rect = camera.visible_rect();
        self.chunks
            .iter()
            .filter(|chunk| {
                chunk.max[0] >= rect[0] - CULL_MARGIN
                    && chunk.min[0] <= rect[2] + CULL_MARGIN
                    && chunk.max[1] >= rect[1] - CULL_MARGIN
                    && chunk.min[1] <= rect[3] + CULL_MARGIN
            })
            .collect()
    }
}

/// Halve an RGBA8 image with a 2×2 box filter (edge texels clamp for odd sizes).
fn downsample_rgba(
    src: &[u8],
    src_width: u32,
    src_height: u32,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let (src_width, src_height) = (src_width as usize, src_height as usize);
    let mut out = vec![0u8; width as usize * height as usize * 4];
    for y in 0..height as usize {
        let y0 = (2 * y).min(src_height - 1);
        let y1 = (2 * y + 1).min(src_height - 1);
        for x in 0..width as usize {
            let x0 = (2 * x).min(src_width - 1);
            let x1 = (2 * x + 1).min(src_width - 1);
            let texels = [
                (y0 * src_width + x0) * 4,
                (y0 * src_width + x1) * 4,
                (y1 * src_width + x0) * 4,
                (y1 * src_width + x1) * 4,
            ];
            let target = (y * width as usize + x) * 4;
            for channel in 0..4 {
                let sum: u32 = texels.iter().map(|t| u32::from(src[t + channel])).sum();
                out[target + channel] = ((sum + 2) / 4) as u8;
            }
        }
    }
    out
}

fn create_map_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    target_format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("map pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(Instance::LAYOUT)],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_fullscreen_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    target_format: wgpu::TextureFormat,
    entry: &str,
    blend: wgpu::BlendState,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("fullscreen pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_wallhole_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    fragment_entry: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("wallhole pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(WallHoleInstance::LAYOUT)],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment_entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: SCENE_FORMAT,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_light_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    target_format: wgpu::TextureFormat,
    instanced: bool,
) -> wgpu::RenderPipeline {
    let vertex_buffers: &[Option<wgpu::VertexBufferLayout>] = if instanced {
        &[Some(LightInstance::LAYOUT)]
    } else {
        &[]
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("light pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: vertex_buffers,
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_falloff(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    lighting: &Lighting,
) -> wgpu::Texture {
    let format = if lighting.falloff_srgb {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("falloff lookup"),
        size: wgpu::Extent3d {
            width: lighting.falloff_width,
            height: lighting.falloff_height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &lighting.falloff_pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(lighting.falloff_width * 4),
            rows_per_image: Some(lighting.falloff_height),
        },
        wgpu::Extent3d {
            width: lighting.falloff_width,
            height: lighting.falloff_height,
            depth_or_array_layers: 1,
        },
    );
    texture
}

fn create_white_light(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("white light"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[255, 255, 255, 255],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("white light bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn upload_instances(
    device: &wgpu::Device,
    label: &str,
    instances: &[Instance],
) -> Option<wgpu::Buffer> {
    if instances.is_empty() {
        return None;
    }
    Some(
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(instances),
            usage: wgpu::BufferUsages::VERTEX,
        }),
    )
}

fn upload_wallhole_instances<T: Pod>(
    device: &wgpu::Device,
    label: &str,
    holes: &[WallHole],
    instance: impl Fn(&WallHole) -> T,
) -> wgpu::Buffer {
    let stride = std::mem::size_of::<T>();
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (holes.len() * stride) as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX,
        mapped_at_creation: true,
    });
    {
        let mut mapped = buffer
            .slice(..)
            .get_mapped_range_mut()
            .expect("new wallhole instance buffer is mapped");
        for (i, hole) in holes.iter().enumerate() {
            let offset = i * stride;
            mapped
                .slice(offset..offset + stride)
                .copy_from_slice(bytemuck::bytes_of(&instance(hole)));
        }
    }
    buffer.unmap();
    buffer
}

fn upload_light_instances(
    device: &wgpu::Device,
    label: &str,
    lights: &[PointLight],
) -> Option<wgpu::Buffer> {
    if lights.is_empty() {
        return None;
    }
    let instances: Vec<LightInstance> = lights.iter().map(LightInstance::new).collect();
    Some(
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(&instances),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        }),
    )
}

fn host_synced_vertices(instances: &[Instance]) -> Vec<OutlineVertex> {
    let mut vertices = Vec::with_capacity(instances.len() * 8);
    for instance in instances {
        let center = instance.center;
        let x = instance.axis_x;
        let y = instance.axis_y;
        let corners = [
            [center[0] - x[0] - y[0], center[1] - x[1] - y[1]],
            [center[0] + x[0] - y[0], center[1] + x[1] - y[1]],
            [center[0] + x[0] + y[0], center[1] + x[1] + y[1]],
            [center[0] - x[0] + y[0], center[1] - x[1] + y[1]],
        ];
        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
            for point in [corners[a], corners[b]] {
                vertices.push(OutlineVertex {
                    position: point,
                    object_id: instance.object_id,
                    type_id: instance.type_id,
                    flags: instance.flags,
                });
            }
        }
    }
    vertices
}

fn mip_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    width: u32,
    height: u32,
    base: &[u8],
) -> wgpu::Texture {
    let atlas_size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let mip_level_count = 32 - atlas_size.width.max(atlas_size.height).leading_zeros();
    let atlas = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: atlas_size,
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    // Each mip level is a 2×2 box filter of the previous one. Resizing every level
    // from the base image with a Triangle filter cost ~290 ms natively for L4's
    // 2048² atlas (more in wasm); the chained box filter is a few milliseconds.
    let mut pixels = std::borrow::Cow::Borrowed(base);
    let (mut width, mut height) = (width, height);
    for level in 0..mip_level_count {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        if level + 1 < mip_level_count {
            let (w, h) = ((width / 2).max(1), (height / 2).max(1));
            // Standalone sprites may have odd dimensions. Include the last row/column.
            let next = if (width > 1 && width % 2 == 1) || (height > 1 && height % 2 == 1) {
                let image = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(
                    width,
                    height,
                    pixels.as_ref(),
                )
                .unwrap();
                image::imageops::resize(&image, w, h, image::imageops::FilterType::Triangle)
                    .into_raw()
            } else {
                downsample_rgba(&pixels, width, height, w, h)
            };
            pixels = std::borrow::Cow::Owned(next);
            (width, height) = (w, h);
        }
    }
    atlas
}

fn map_binding(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("map bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn atlas_rect(uv: [f32; 4], width: u32, height: u32) -> [u32; 4] {
    // Atlas UV endpoints are texel centers; both endpoints belong to the sprite.
    let [u, v, s, t] = uv;
    let x = (u.min(s) * width as f32) as u32;
    let y = (v.min(t) * height as f32) as u32;
    [
        x,
        y,
        (u.max(s) * width as f32) as u32 - x + 1,
        (v.max(t) * height as f32) as u32 - y + 1,
    ]
}

struct SpriteBatch {
    buffer: Option<wgpu::Buffer>,
    runs: Vec<(std::ops::Range<u32>, Option<usize>)>,
}

impl SpriteBatch {
    fn upload(
        device: &wgpu::Device,
        label: &str,
        instances: &[Instance],
        mut tile_for: impl FnMut([f32; 4]) -> usize,
    ) -> Self {
        let mut runs: Vec<(std::ops::Range<u32>, Option<usize>)> = Vec::new();
        let mut data = std::borrow::Cow::Borrowed(instances);
        for (i, instance) in instances.iter().enumerate() {
            let tile = (instance.flags & crate::scene::FLAG_TILED != 0).then(|| {
                let [u, v, s, t] = instance.uv;
                let left = f32::from(u > s);
                let bottom = f32::from(v >= t);
                data.to_mut()[i].uv = [left, bottom, 1. - left, 1. - bottom];
                tile_for(instance.uv)
            });
            if let Some((range, previous)) = runs.last_mut()
                && *previous == tile
            {
                range.end += 1;
            } else {
                runs.push((i as u32..i as u32 + 1, tile));
            }
        }
        Self {
            buffer: upload_instances(device, label, &data),
            runs,
        }
    }
}

fn draw_buffer(
    pass: &mut wgpu::RenderPass<'_>,
    buffer: Option<&wgpu::Buffer>,
    instances: std::ops::Range<u32>,
) {
    let Some(buffer) = buffer else {
        return;
    };
    if instances.is_empty() {
        return;
    }
    pass.set_vertex_buffer(0, buffer.slice(..));
    pass.draw(0..6, instances);
}

fn draw_chunk_blocks(pass: &mut wgpu::RenderPass<'_>, chunks: &[&ChunkGpu]) {
    for chunk in chunks {
        let Some(buffer) = &chunk.buffer else {
            continue;
        };
        if chunk.block_count == 0 {
            continue;
        }
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..6, 0..chunk.block_count);
    }
}

fn draw_chunk_liquids(pass: &mut wgpu::RenderPass<'_>, chunks: &[&ChunkGpu], layer_index: usize) {
    for chunk in chunks {
        let Some(buffer) = &chunk.buffer else {
            continue;
        };
        let (start, count) = if layer_index == 0 {
            (chunk.block_count, chunk.liquid_below_count)
        } else {
            (
                chunk.block_count + chunk.liquid_below_count,
                chunk.liquid_above_count,
            )
        };
        if count == 0 {
            continue;
        }
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..6, start..start + count);
    }
}

fn view_matrix(camera: &ViewCamera) -> [[f32; 4]; 4] {
    let sx = 2.0 * camera.pixels_per_unit / camera.viewport[0].max(1.0);
    let sy = 2.0 * camera.pixels_per_unit / camera.viewport[1].max(1.0);
    [
        [sx, 0.0, 0.0, 0.0],
        [0.0, sy, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [-camera.center[0] * sx, -camera.center[1] * sy, 0.0, 1.0],
    ]
}

#[cfg(test)]
mod tests {
    use super::{
        WwmrOrigins, downsample_rgba, host_synced_vertices, resolve_background,
        wallhole_layer_uv_scale,
    };
    use crate::scene::Instance;
    use cu_world_map_core::WwmrMode;

    #[test]
    fn host_synced_outline_uses_eight_vertices_and_keeps_object_id() {
        let instance = Instance {
            center: [2.0, 3.0],
            axis_x: [1.0, 0.0],
            axis_y: [0.0, 2.0],
            object_id: 7,
            ..Default::default()
        };
        let vertices = host_synced_vertices(&[instance]);
        assert_eq!(vertices.len(), 8);
        assert!(vertices.iter().all(|vertex| vertex.object_id == 7));
        assert_eq!(vertices[0].position, [1.0, 1.0]);
        assert_eq!(vertices[1].position, [3.0, 1.0]);
        assert_eq!(vertices[6].position, [1.0, 5.0]);
    }

    #[test]
    fn wallhole_layer_uv_scale_uses_both_half_sizes_and_flips_y() {
        let scale = wallhole_layer_uv_scale(8.0, 4.0);
        assert_eq!(scale, [0.0625, -0.125]);
    }

    #[test]
    fn wwmr_modes_select_origin_scale_or_no_draw() {
        let origins = WwmrOrigins {
            native: [2.5, 6.0],
            per_point: [-0.5, -2.0],
        };
        assert_eq!(origins.mapping(WwmrMode::Native), Some(([2.5, 6.0], 1.0)));
        assert_eq!(
            origins.mapping(WwmrMode::PerPoint),
            Some(([-0.5, -2.0], 0.26))
        );
        assert_eq!(origins.mapping(WwmrMode::Off), None);
    }

    #[test]
    fn background_follows_export_by_default() {
        let export = wgpu::Color {
            r: 0.1,
            g: 0.2,
            b: 0.3,
            a: 1.0,
        };
        let settings = cu_world_map_core::BackgroundSettings::default();
        assert_eq!(resolve_background(export, &settings), export);
    }

    #[test]
    fn custom_background_uses_linear_srgb() {
        let export = wgpu::Color {
            r: 0.1,
            g: 0.2,
            b: 0.3,
            a: 1.0,
        };
        let settings = cu_world_map_core::BackgroundSettings {
            follow_export: false,
            color: Some([255, 128, 0]),
        };
        let color = resolve_background(export, &settings);
        assert!((color.r - 1.0).abs() < 1e-6);
        assert!((color.g - 0.215_86).abs() < 1e-3);
        assert_eq!(color.b, 0.0);
    }

    #[test]
    fn custom_background_without_color_falls_back_to_export() {
        let export = wgpu::Color {
            r: 0.1,
            g: 0.2,
            b: 0.3,
            a: 1.0,
        };
        let settings = cu_world_map_core::BackgroundSettings {
            follow_export: false,
            color: None,
        };
        assert_eq!(resolve_background(export, &settings), export);
    }

    #[test]
    fn downsampling_averages_two_by_two_blocks() {
        // 2×2 → 1×1: per-channel rounded mean.
        let src = [
            0, 10, 255, 255, 1, 20, 255, 255, //
            2, 30, 0, 0, 4, 41, 0, 1,
        ];
        assert_eq!(downsample_rgba(&src, 2, 2, 1, 1), vec![2, 25, 128, 128]);
    }

    #[test]
    fn downsampling_clamps_odd_edges() {
        // 3×1 → 1×1 reads columns 0 and 1; 1×3 → 1×1 reads rows 0 and 1 (clamped x).
        let row = [100, 0, 0, 0, 200, 0, 0, 0, 9, 9, 9, 9];
        assert_eq!(downsample_rgba(&row, 3, 1, 1, 1), vec![150, 0, 0, 0]);
        assert_eq!(downsample_rgba(&row, 1, 3, 1, 1), vec![150, 0, 0, 0]);
    }
}
