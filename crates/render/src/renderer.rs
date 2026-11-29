//! wgpu resources and draw order for the map.
//!
//! Everything the core renderer needs uses a render pipeline; no compute pass
//! and no per-object JavaScript calls. A WebGL fallback can reuse the same
//! scene instances.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::ViewCamera;
use crate::scene::{Instance, Scene};

const CULL_MARGIN: f32 = 4.0;

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    liquid_pipeline: wgpu::RenderPipeline,
    blit_pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    blit_layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    _atlas: wgpu::Texture,
    _sampler: wgpu::Sampler,
    chunks: Vec<ChunkGpu>,
    below: Option<wgpu::Buffer>,
    below_count: u32,
    above: Option<wgpu::Buffer>,
    above_count: u32,
    background: wgpu::Color,
    liquid_above_blocks: bool,
    has_liquids: bool,
    render_format: wgpu::TextureFormat,
    liquid_layer: Option<LiquidLayer>,
}

struct ChunkGpu {
    min: [f32; 2],
    max: [f32; 2],
    buffer: Option<wgpu::Buffer>,
    block_count: u32,
    liquid_count: u32,
}

struct LiquidLayer {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view: [[f32; 4]; 4],
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        target_format: wgpu::TextureFormat,
    ) -> Self {
        let atlas_size = wgpu::Extent3d {
            width: scene.atlas_width.max(1),
            height: scene.atlas_height.max(1),
            depth_or_array_layers: 1,
        };
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sprite atlas"),
            size: atlas_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &scene.atlas_pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(scene.atlas_width * 4),
                rows_per_image: Some(scene.atlas_height),
            },
            atlas_size,
        );
        let atlas_view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sprite sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("map uniforms"),
            size: std::mem::size_of::<Uniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map bind group layout"),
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
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("map bind group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("map shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("map.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("map pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = create_map_pipeline(
            device,
            &pipeline_layout,
            &shader,
            target_format,
            wgpu::BlendState::ALPHA_BLENDING,
        );
        let liquid_pipeline = create_map_pipeline(
            device,
            &pipeline_layout,
            &shader,
            target_format,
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
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let chunks = scene
            .chunks
            .iter()
            .filter(|chunk| !chunk.instances.is_empty())
            .map(|chunk| ChunkGpu {
                min: chunk.min,
                max: chunk.max,
                buffer: upload_instances(device, "chunk instances", &chunk.instances),
                block_count: chunk.block_count,
                liquid_count: chunk.liquid_count,
            })
            .collect();
        let below = upload_instances(device, "below instances", &scene.below);
        let above = upload_instances(device, "above instances", &scene.above);
        let has_liquids = scene.chunks.iter().any(|chunk| chunk.liquid_count > 0);

        Self {
            device: device.clone(),
            queue: queue.clone(),
            pipeline,
            liquid_pipeline,
            blit_pipeline,
            bind_group,
            blit_layout,
            uniforms: uniform_buffer,
            _atlas: atlas,
            _sampler: sampler,
            chunks,
            below,
            below_count: scene.below.len() as u32,
            above,
            above_count: scene.above.len() as u32,
            background: wgpu::Color {
                r: f64::from(scene.background[0]),
                g: f64::from(scene.background[1]),
                b: f64::from(scene.background[2]),
                a: f64::from(scene.background[3]),
            },
            liquid_above_blocks: scene.liquid_sort > scene.block_sort,
            has_liquids,
            render_format: target_format,
            liquid_layer: None,
        }
    }

    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        camera: &ViewCamera,
    ) {
        let width = camera.viewport[0].max(0.0).round() as u32;
        let height = camera.viewport[1].max(0.0).round() as u32;
        if width == 0 || height == 0 {
            return;
        }

        self.queue.write_buffer(
            &self.uniforms,
            0,
            bytemuck::bytes_of(&Uniforms {
                view: view_matrix(camera),
            }),
        );

        if self.has_liquids {
            self.ensure_liquid_layer(width, height);
        }
        let visible = self.visible_chunks(camera);
        if self.has_liquids {
            self.draw_liquid_layer(encoder, &visible);
        }

        let attachment = Some(wgpu::RenderPassColorAttachment {
            view,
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);

        draw_buffer(&mut pass, self.below.as_ref(), self.below_count);
        if !self.liquid_above_blocks {
            self.blit_liquids(&mut pass);
        }
        draw_chunk_blocks(&mut pass, &visible);
        if self.liquid_above_blocks {
            self.blit_liquids(&mut pass);
        }
        draw_buffer(&mut pass, self.above.as_ref(), self.above_count);
    }

    fn ensure_liquid_layer(&mut self, width: u32, height: u32) {
        if self
            .liquid_layer
            .as_ref()
            .is_some_and(|layer| layer.width == width && layer.height == height)
        {
            return;
        }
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
            format: self.render_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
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
        self.liquid_layer = Some(LiquidLayer {
            width,
            height,
            _texture: texture,
            view,
            bind_group,
        });
    }

    fn draw_liquid_layer(&self, encoder: &mut wgpu::CommandEncoder, chunks: &[&ChunkGpu]) {
        let Some(layer) = &self.liquid_layer else {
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
        pass.set_pipeline(&self.liquid_pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        draw_chunk_liquids(&mut pass, chunks);
    }

    fn blit_liquids(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(layer) = &self.liquid_layer else {
            return;
        };
        pass.set_pipeline(&self.blit_pipeline);
        pass.set_bind_group(0, &layer.bind_group, &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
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

fn draw_buffer(pass: &mut wgpu::RenderPass<'_>, buffer: Option<&wgpu::Buffer>, count: u32) {
    let Some(buffer) = buffer else {
        return;
    };
    if count == 0 {
        return;
    }
    pass.set_vertex_buffer(0, buffer.slice(..));
    pass.draw(0..6, 0..count);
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

fn draw_chunk_liquids(pass: &mut wgpu::RenderPass<'_>, chunks: &[&ChunkGpu]) {
    for chunk in chunks {
        let Some(buffer) = &chunk.buffer else {
            continue;
        };
        if chunk.liquid_count == 0 {
            continue;
        }
        let start = chunk.block_count;
        let end = start + chunk.liquid_count;
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..6, start..end);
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
