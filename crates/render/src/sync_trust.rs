//! Client tile checks, indexed in the export's [cx][cy] order.
use bytemuck::{Pod, Zeroable};
use cu_world_map_core::document::{SyncFile, SyncRegion};
use serde::{Deserialize, Serialize};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct SyncLayout {
    grid: [u32; 2],
    chunk_tiles: u32,
    region: SyncRegion,
    log_installed: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SyncCell {
    // Negative means unchecked. Preserve the export precision across the worker.
    seconds: f64,
    assistant: u32,
    padding: u32,
}

impl SyncCell {
    fn band(self) -> u32 {
        match self.seconds {
            age if age < 0.0 => 3,
            age if age <= 10.0 => 0,
            age if age <= 60.0 => 1,
            _ => 2,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SyncGrid {
    pub layout: SyncLayout,
    pub cells: Vec<SyncCell>,
}

#[derive(Debug, Serialize)]
pub struct SyncPick {
    pub cx: u32,
    pub cy: u32,
    pub seconds_ago: Option<f64>,
    pub source: Option<&'static str>,
    pub in_region: bool,
    pub log_installed: bool,
}

impl SyncGrid {
    pub fn build(sync: &SyncFile, width: u32, height: u32) -> Option<Self> {
        let size = sync.sync_chunk_tiles;
        if size == 0 || sync.role != "client" {
            return None;
        }
        let grid = [
            sync.grid[0].min(width.div_ceil(size)),
            sync.grid[1].min(height.div_ceil(size)),
        ];
        let log_installed = sync.tiles.log.as_deref() == Some("installed");
        let mut cells = Vec::new();
        if log_installed {
            let checked = sync.tiles.checked_seconds_ago.as_deref();
            let confirmed = sync
                .tiles
                .map_sync
                .as_ref()
                .and_then(|m| m.confirmed_seconds_ago.as_deref());
            for x in 0..grid[0] as usize {
                for y in 0..grid[1] as usize {
                    let age = |table: Option<&[Vec<Option<f64>>]>| {
                        table?
                            .get(x)?
                            .get(y)?
                            .filter(|s| s.is_finite() && *s >= 0.0)
                    };
                    let helper_age = age(confirmed);
                    let seconds = match (age(checked), helper_age) {
                        (Some(a), Some(b)) => a.min(b),
                        (a, b) => a.or(b).unwrap_or(-1.0),
                    };
                    cells.push(SyncCell {
                        seconds,
                        assistant: u32::from(helper_age.is_some()),
                        padding: 0,
                    });
                }
            }
        }
        Some(Self {
            layout: SyncLayout {
                grid,
                chunk_tiles: size,
                region: sync.tiles.region_now,
                log_installed,
            },
            cells,
        })
    }

    pub fn pick(&self, block_x: i32, block_y: i32) -> Option<SyncPick> {
        let layout = self.layout;
        let cx = u32::try_from(block_x).ok()? / layout.chunk_tiles;
        let cy = u32::try_from(block_y).ok()? / layout.chunk_tiles;
        if cx >= layout.grid[0] || cy >= layout.grid[1] {
            return None;
        }
        let [left, bottom, right, top] = layout.region_bounds();
        let in_region = (left..right).contains(&cx) && (bottom..top).contains(&cy);
        if !in_region && !layout.log_installed {
            return None;
        }
        let cell = self
            .cells
            .get(cx as usize * layout.grid[1] as usize + cy as usize);
        let seconds_ago = cell.filter(|c| c.seconds >= 0.0).map(|c| c.seconds);
        let source = cell.filter(|_| seconds_ago.is_some()).map(|c| {
            if c.assistant != 0 {
                "assistant"
            } else {
                "together"
            }
        });
        Some(SyncPick {
            cx,
            cy,
            seconds_ago,
            source,
            in_region,
            log_installed: layout.log_installed,
        })
    }

    fn rectangles(&self, world_size: [u32; 2], origin: [f32; 2]) -> Vec<Rectangle> {
        let layout = self.layout;
        let rect = |[x, y, right, top]: [u32; 4], band, edges| {
            let tile = |v: u32, axis: usize| {
                v.saturating_mul(layout.chunk_tiles).min(world_size[axis]) as f32 + origin[axis]
            };
            Rectangle {
                bounds: [tile(x, 0), tile(y, 1), tile(right, 0), tile(top, 1)],
                band,
                edges,
            }
        };
        let mut rectangles = Vec::with_capacity(self.cells.len() + 1);
        for (i, cell) in self.cells.iter().enumerate() {
            let x = (i / layout.grid[1] as usize) as u32;
            let y = (i % layout.grid[1] as usize) as u32;
            let right = x + 1;
            let top = y + 1;
            let edges =
                u32::from(right == layout.grid[0]) | (u32::from(top == layout.grid[1]) << 1);
            rectangles.push(rect([x, y, right, top], cell.band(), edges));
        }
        let region = layout.region_bounds();
        if region[0] < region[2] && region[1] < region[3] {
            rectangles.push(rect(region, 4, 3));
        }
        rectangles
    }
}

impl SyncLayout {
    fn region_bounds(self) -> [u32; 4] {
        let r = self.region;
        let clip = |v: i32, axis: usize| (v.max(0) as u32).min(self.grid[axis]);
        [
            clip(r.x, 0),
            clip(r.y, 1),
            clip(r.x.saturating_add(r.w), 0),
            clip(r.y.saturating_add(r.h), 1),
        ]
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Rectangle {
    bounds: [f32; 4],
    band: u32,
    edges: u32,
}

pub(crate) struct SyncTrustLayer {
    pipeline: wgpu::RenderPipeline,
    camera: wgpu::BindGroup,
    rectangles: wgpu::Buffer,
    count: u32,
}

impl SyncTrustLayer {
    pub(crate) fn buffer_bytes(&self) -> u64 {
        self.rectangles.size()
    }

    pub(crate) fn new(
        device: &wgpu::Device,
        grid: &SyncGrid,
        scene: &crate::Scene,
        camera: &wgpu::Buffer,
        format: wgpu::TextureFormat,
    ) -> Option<Self> {
        let instances = grid.rectangles(
            [scene.width, scene.height],
            [-scene.half_width, -scene.half_height],
        );
        if instances.is_empty() {
            return None;
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sync trust shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("sync_trust.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sync trust overlay"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Rectangle>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Uint32, 2 => Uint32],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let camera = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sync trust camera"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let rectangles = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sync trust rectangles"),
            contents: bytemuck::cast_slice(&instances),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Some(Self {
            pipeline,
            camera,
            rectangles,
            count: instances.len() as u32,
        })
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera, &[]);
        pass.set_vertex_buffer(0, self.rectangles.slice(..));
        pass.draw(0..6, 0..self.count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> SyncFile {
        serde_json::from_value(json!({
            "role":"client", "sync_chunk_tiles":3, "grid":[3,2],
            "tiles": {"log":"installed", "region_now":{"x":1,"y":0,"w":2,"h":1},
                "checked_seconds_ago":[[10,10.01],[60,60.01],[null]],
                "map_sync":{"version":"1", "state":"idle", "regions_requested":2, "chunks_received":1,
                    "confirmed_seconds_ago":[[null,22],[null,null],[3.5]]}},
            "fluid":{"regions":[]}
        })).unwrap()
    }

    #[test]
    fn boundaries_and_sources_follow_export_axes_and_tile_size() {
        let grid = SyncGrid::build(&sample(), 8, 6).unwrap();
        let rectangles = grid.rectangles([8, 6], [-4., -3.]);
        assert_eq!(
            rectangles.iter().map(|r| r.band).collect::<Vec<_>>(),
            [0, 1, 1, 2, 0, 3, 4]
        );
        assert_eq!(rectangles[2].bounds, [-1., -3., 2., 0.]);
        assert_eq!(rectangles[6].bounds, [-1., -3., 4., 0.]);
        let assistant = grid.pick(2, 4).unwrap();
        assert_eq!((assistant.cx, assistant.cy), (0, 1));
        assert_eq!(assistant.seconds_ago, Some(10.01));
        assert_eq!(assistant.source, Some("assistant"));
        assert!(!assistant.in_region);
        let together = grid.pick(3, 2).unwrap();
        assert_eq!(together.source, Some("together"));
        assert!(together.in_region);
        assert_eq!(grid.pick(7, 1).unwrap().seconds_ago, Some(3.5));
        assert!(grid.pick(7, 4).unwrap().source.is_none());
        assert!(grid.pick(-1, 0).is_none());
    }

    #[test]
    fn old_exports_and_unavailable_logs_keep_their_region() {
        let mut sync = sample();
        sync.tiles.map_sync = None;
        assert_eq!(
            SyncGrid::build(&sync, 8, 6)
                .unwrap()
                .pick(0, 3)
                .unwrap()
                .source,
            Some("together")
        );
        for log in [None, Some("missing"), Some("failed")] {
            sync.tiles.log = log.map(str::to_string);
            let grid = SyncGrid::build(&sync, 8, 6).unwrap();
            assert_eq!(grid.rectangles([8, 6], [0., 0.]).len(), 1);
            assert!(grid.pick(0, 0).is_none());
            let pick = grid.pick(6, 0).unwrap();
            assert!(
                pick.in_region
                    && !pick.log_installed
                    && pick.source.is_none()
                    && pick.seconds_ago.is_none()
            );
        }
        sync.role = "host".to_owned();
        assert!(SyncGrid::build(&sync, 8, 6).is_none());
    }
}
