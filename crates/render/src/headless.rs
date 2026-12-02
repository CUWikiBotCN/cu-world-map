//! Native-only offscreen rendering. Used for tests and image comparisons.

use crate::ViewCamera;
use crate::renderer::Renderer;
use crate::scene::Scene;

#[derive(Debug, thiserror::Error)]
pub enum HeadlessError {
    #[error("no GPU adapter: {0}")]
    Adapter(String),
    #[error("GPU device: {0}")]
    Device(String),
    #[error("readback mapping: {0}")]
    Map(String),
}

pub struct HeadlessRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
}

impl HeadlessRenderer {
    pub fn new(scene: &Scene) -> Result<Self, HeadlessError> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|error| HeadlessError::Adapter(error.to_string()))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("cu-world-map headless"),
            ..Default::default()
        }))
        .map_err(|error| HeadlessError::Device(error.to_string()))?;
        let renderer = Renderer::new(&device, &queue, scene, wgpu::TextureFormat::Rgba8UnormSrgb);
        Ok(Self {
            device,
            queue,
            renderer,
        })
    }

    pub fn set_lighting(&mut self, enabled: bool) {
        self.renderer.set_lighting(enabled);
    }

    pub fn set_fullbright(&mut self, enabled: bool) {
        self.renderer.set_fullbright(enabled);
    }

    pub fn set_post_enabled(&mut self, enabled: bool) {
        self.renderer.set_post_enabled(enabled);
    }

    pub fn render(
        &mut self,
        width: u32,
        height: u32,
        camera: &ViewCamera,
    ) -> Result<Vec<u8>, HeadlessError> {
        self.render_region(width, height, camera, None)
    }

    fn render_region(
        &mut self,
        width: u32,
        height: u32,
        camera: &ViewCamera,
        full_camera: Option<&ViewCamera>,
    ) -> Result<Vec<u8>, HeadlessError> {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("headless target"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let bytes_per_row = (width * 4).div_ceil(256) * 256;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("headless readback"),
            size: u64::from(bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("headless encoder"),
            });
        if let Some(full_camera) = full_camera {
            self.renderer
                .draw_full_tile(&mut encoder, &view, camera, full_camera);
        } else {
            self.renderer.draw(&mut encoder, &view, camera);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            size,
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = readback.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| HeadlessError::Map(error.to_string()))?;
        receiver
            .recv()
            .map_err(|error| HeadlessError::Map(error.to_string()))?
            .map_err(|error| HeadlessError::Map(error.to_string()))?;

        let data = slice
            .get_mapped_range()
            .map_err(|error| HeadlessError::Map(error.to_string()))?;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            let start = (row * bytes_per_row) as usize;
            pixels.extend_from_slice(&data[start..start + (width * 4) as usize]);
        }
        drop(data);
        readback.unmap();
        Ok(pixels)
    }
}

#[test]
fn tiled_sprite_repeats_its_transparent_border_and_bright_center() {
    use crate::scene::{FLAG_TILED, Instance};
    use cu_world_map_core::{Export, GroupRegistry};

    let export = Export::open_zip(include_bytes!("../../../fixtures/synthetic.cuwe.zip")).unwrap();
    let mut scene = crate::build_scene(&export, &GroupRegistry::embedded()).unwrap();
    // A 4x4 sprite in the left half of an 8x4 atlas. Only its middle 2x2 texels glow.
    scene.atlas_width = 8;
    scene.atlas_height = 4;
    scene.atlas_pixels = vec![0; 8 * 4 * 4];
    for y in 1..3 {
        for x in 1..3 {
            let offset = (y * 8 + x) * 4;
            scene.atlas_pixels[offset..offset + 4].copy_from_slice(&[255, 0, 0, 255]);
        }
    }
    for row in scene.atlas_pixels.as_chunks_mut::<32>().0 {
        for pixel in row[16..].as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&[0, 255, 0, 255]);
        }
    }
    let center = [1024., 1024.]; // Clear of the fixture's terrain and objects.
    scene.above.push(Instance {
        center,
        axis_x: [8., 0.],
        axis_y: [0., 4.],
        uv: [0.5 / 8., 3.5 / 4., 3.5 / 8., 0.5 / 4.],
        color: [1.; 4],
        flags: FLAG_TILED,
        tile_repeat: [2., 1.],
        ..Instance::default()
    });
    let distant = [1056., 1024.];
    scene.above.push(Instance {
        center: distant,
        tile_repeat: [256., 256.],
        ..*scene.above.last().unwrap()
    });
    let mut renderer = match HeadlessRenderer::new(&scene) {
        Ok(renderer) => renderer,
        Err(HeadlessError::Adapter(message) | HeadlessError::Device(message)) => {
            eprintln!("skipping GPU tiled sprite test: {message}");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    renderer.set_post_enabled(false);
    let camera = ViewCamera::new(center, 4., [64., 32.]);
    let image = renderer.render(64, 32, &camera).unwrap();
    let red = |x: usize| image[(16 * 64 + x) * 4];
    assert!(red(16) > 200 && red(48) > 200, "both centers should glow");
    assert!(
        red(31) < 100 && red(32) < 100,
        "both borders should be dark"
    );
    let camera = ViewCamera::new(distant, 4., [64., 32.]);
    let pixels = renderer.render(64, 32, &camera).unwrap();
    let sample = &pixels[(16 * 64 + 32) * 4..][..3];
    assert!(
        sample[0] > sample[1],
        "atlas neighbor leaked into tile: {sample:?}"
    );
}

#[test]
fn flat_liquids_draw_visible_pixels() {
    use cu_world_map_core::{Export, GroupRegistry, LiquidShading, ViewSettings};

    let export = Export::open_zip(include_bytes!("../../../fixtures/synthetic.cuwe.zip")).unwrap();
    let scene = crate::build_scene(&export, &GroupRegistry::embedded()).unwrap();
    let mut renderer = match HeadlessRenderer::new(&scene) {
        Ok(renderer) => renderer,
        Err(HeadlessError::Adapter(message) | HeadlessError::Device(message)) => {
            eprintln!("skipping GPU liquid test: {message}");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    let camera = ViewCamera::new([0., 0.], 2., [256., 256.]);
    let mut settings = ViewSettings::default();
    settings.liquids.shading = LiquidShading::Flat;
    renderer.renderer.apply(&settings);
    let flat = renderer.render(256, 256, &camera).unwrap();
    settings.liquids.enabled = false;
    renderer.renderer.apply(&settings);
    let hidden = renderer.render(256, 256, &camera).unwrap();
    let (pixels, _) = flat.as_chunks::<4>();
    assert!(pixels.iter().any(|p| p[..3] != [0, 0, 0]));
    assert!(
        flat != hidden,
        "flat liquids should contribute to the frame"
    );
}

#[test]
fn object_search_rings_follow_the_camera_and_clear_completely() {
    use cu_world_map_core::{Export, GroupRegistry};

    let export = Export::open_zip(include_bytes!("../../../fixtures/synthetic.cuwe.zip")).unwrap();
    let scene = crate::build_scene(&export, &GroupRegistry::embedded()).unwrap();
    let key = "players/experiment".to_owned();
    let player = scene
        .search_roots
        .iter()
        .find(|root| scene.types[root.type_id as usize].key == key)
        .unwrap();
    let mut renderer = match HeadlessRenderer::new(&scene) {
        Ok(renderer) => renderer,
        Err(HeadlessError::Adapter(message) | HeadlessError::Device(message)) => {
            eprintln!("skipping GPU search test: {message}");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    for (zoom, post) in [(2., true), (12., false)] {
        renderer.set_post_enabled(post);
        let camera = ViewCamera::new(
            [player.position[0] - 2., player.position[1]],
            zoom,
            [128., 128.],
        );
        let base = renderer.render(128, 128, &camera).unwrap();
        renderer
            .renderer
            .set_search_types(std::slice::from_ref(&key));
        let marked = renderer.render(128, 128, &camera).unwrap();
        let [x, y] = camera.world_to_screen(player.position);
        let pixel = (y as usize * 128 + x as usize + 5) * 4;
        assert_ne!(marked[pixel..pixel + 3], base[pixel..pixel + 3]);
        assert_eq!(marked[pixel], 255);
        renderer.renderer.set_search_types(&[]);
        assert_eq!(renderer.render(128, 128, &camera).unwrap(), base);
    }
}

#[test]
fn full_export_tiles_match_one_lit_frame_and_leave_view_bloom_enabled() {
    use crate::{
        bloom::BloomSettings,
        scene::{Lighting, PointLight},
    };
    use cu_world_map_core::{Export, GroupRegistry, ViewSettings};

    let export = Export::open_zip(include_bytes!("../../../fixtures/synthetic.cuwe.zip")).unwrap();
    let mut scene = crate::build_scene(&export, &GroupRegistry::embedded()).unwrap();
    let light = PointLight {
        center: [0., 0.],
        outer_radius: 12.,
        inner_radius: 2.,
        color: [0.6, 0.5, 0.3, 1.],
        direction: [0., 1.],
        inner_angle: 1.,
        outer_angle: 1.,
        falloff: 1.,
        type_id: 0,
        owner_id: 0,
    };
    scene.lighting = Some(Lighting {
        ambient: [0.35; 3],
        points: vec![light],
        volumes: vec![light],
        volume_groups: vec![crate::scene::VolumeGroup {
            layer: 1,
            stage: crate::scene::VolumeStage::Above,
            sprite_offset: scene.above.len() as u32,
            lights: 0..1,
        }],
        falloff_width: 16,
        falloff_height: 2,
        falloff_srgb: false,
        falloff_pixels: (0..32).flat_map(|i| [((i % 16) * 17) as u8; 4]).collect(),
    });
    scene.grading = crate::grading::Grading::from_post_processing(Some(&serde_json::json!({
        "components": { "ColorAdjustments": { "active": true, "parameters": {
            "postExposure": { "override": true, "value": 0.3 }
        } } }
    })));
    scene.bloom = Some(BloomSettings {
        threshold: 0.,
        knee: 0.1,
        clamp: 16.,
        intensity: 2.,
        tint: [1.; 3],
        scatter: 0.5,
        iterations: 4,
    });
    // Two overlapping lights on either side of an opaque foreground sprite.
    let test_center = [1024., 1024.];
    let cut = scene.above.len() as u32;
    scene.above.push(crate::scene::Instance {
        center: test_center,
        axis_x: [2., 0.],
        axis_y: [0., 2.],
        uv: scene.white_uv,
        color: [0., 0., 0., 1.],
        ..Default::default()
    });
    let lighting = scene.lighting.as_mut().unwrap();
    for (channel, offset) in [(0, cut), (1, cut + 1)] {
        let mut color = [0., 0., 0., 1.];
        color[channel] = 1.;
        let start = lighting.volumes.len() as u32;
        lighting.volumes.push(PointLight {
            center: test_center,
            color,
            ..light
        });
        lighting.volume_groups.push(crate::scene::VolumeGroup {
            layer: i64::from(channel as i32 + 1),
            stage: crate::scene::VolumeStage::Above,
            sprite_offset: offset,
            lights: start..start + 1,
        });
    }
    let mut renderer = match HeadlessRenderer::new(&scene) {
        Ok(renderer) => renderer,
        Err(HeadlessError::Adapter(message) | HeadlessError::Device(message)) => {
            eprintln!("skipping GPU export test: {message}");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    renderer.set_post_enabled(false);
    let ordering = renderer
        .render(64, 64, &ViewCamera::new(test_center, 8., [64., 64.]))
        .unwrap();
    let pixel = |x| &ordering[(32 * 64 + x) * 4..][..3];
    let inside = pixel(32usize);
    let outside = pixel(53usize);
    assert!(
        inside[0] < 5 && inside[1] > 80 && outside[0] > 80,
        "volume order: {inside:?} {outside:?}"
    );
    let camera = ViewCamera::new([0., 0.], 8., [512., 384.]);
    let mut settings = ViewSettings::default();
    settings.post.posterize_steps = Some(56);
    settings.post.brightness = Some(0.21);
    let mut previous = None;
    for lighting in [
        cu_world_map_core::LightingMode::Game,
        cu_world_map_core::LightingMode::Unlit,
    ] {
        settings.lighting = lighting;
        settings.post.bloom = false;
        renderer.renderer.apply(&settings);
        let expected = renderer.render(512, 384, &camera).unwrap();
        if let Some(lit) = previous.replace(expected.clone()) {
            assert!(lit != expected, "lighting should affect the reference");
        }
        settings.post.bloom = true;
        renderer.renderer.apply(&settings);
        let with_bloom = renderer.render(512, 384, &camera).unwrap();
        let mut stitched = vec![0u8; expected.len()];
        // Asymmetric cuts exercise both axes and camera origins between light-map texels.
        for (y, h) in [(0u32, 181u32), (181, 203)] {
            for (x, w) in [(0u32, 249u32), (249, 263)] {
                let tile = crate::export::ExportTile::new(&camera, x, y, w, h, true);
                let [rw, rh] = tile.camera.viewport.map(|v| v as u32);
                let data = renderer
                    .render_region(rw, rh, &tile.camera, Some(&camera))
                    .unwrap();
                for row in 0..h {
                    let from = ((row + tile.crop[1]) * rw + tile.crop[0]) as usize * 4;
                    let to = ((row + y) * 512 + x) as usize * 4;
                    stitched[to..to + w as usize * 4]
                        .copy_from_slice(&data[from..from + w as usize * 4]);
                }
            }
        }
        let changed = with_bloom
            .iter()
            .zip(&stitched)
            .filter(|(a, b)| a.abs_diff(**b) > 2)
            .count();
        assert!(changed < 32, "{changed} channels differ after stitching");
        let view = renderer.render(512, 384, &camera).unwrap();
        assert!(
            expected
                .iter()
                .zip(view)
                .filter(|(a, b)| a.abs_diff(*b) > 2)
                .count()
                > 100
        );
    }
}

#[cfg(test)]
mod sync_overlay_tests {
    use super::*;
    use crate::sync_trust::SyncGrid;
    use cu_world_map_core::{Export, GroupRegistry, ViewSettings};
    use std::sync::Arc;

    fn with_sync_grid(tiles: serde_json::Value) -> Option<HeadlessRenderer> {
        let export =
            Export::open_zip(include_bytes!("../../../fixtures/synthetic.cuwe.zip")).unwrap();
        let mut scene = crate::build_scene(&export, &GroupRegistry::embedded()).unwrap();
        let sync = serde_json::from_value(serde_json::json!({
            "role": "client", "grid": [4,4], "sync_chunk_tiles": 32,
            "tiles": tiles, "fluid": {"regions": []}
        }))
        .unwrap();
        scene.client_export = true;
        Arc::make_mut(&mut scene.pick).sync = SyncGrid::build(&sync, scene.width, scene.height);
        match HeadlessRenderer::new(&scene) {
            Ok(renderer) => Some(renderer),
            Err(HeadlessError::Adapter(message) | HeadlessError::Device(message)) => {
                eprintln!("skipping GPU sync test: {message}");
                None
            }
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn unavailable_sync_log_draws_only_two_pixel_dashes_at_each_zoom() {
        let Some(mut renderer) = with_sync_grid(serde_json::json!({
            "region_now": {"x":2, "y":2, "w":1, "h":1}
        })) else {
            return;
        };
        let mut settings = ViewSettings::default();
        settings.post.enabled = false;
        for zoom in [1., 2.] {
            let camera = ViewCamera::new([0., 0.], zoom, [256., 256.]);
            settings.sync_overlay = false;
            renderer.renderer.apply(&settings);
            let base = renderer.render(256, 256, &camera).unwrap();
            settings.sync_overlay = true;
            renderer.renderer.apply(&settings);
            let marked = renderer.render(256, 256, &camera).unwrap();
            let changed = |x: usize, y: usize| {
                let i = (y * 256 + x) * 4;
                base[i..i + 3] != marked[i..i + 3]
            };
            // Left border at world x=0; four pixels up from the corner is a dash.
            assert!(
                !changed(127, 123) && changed(128, 123) && changed(129, 123) && !changed(130, 123)
            );
            assert!(!changed(128, 120) && !changed(140, 115));
        }
    }

    #[test]
    fn each_sync_band_blends_a_one_pixel_border_and_its_fill_at_each_zoom() {
        let Some(mut renderer) = with_sync_grid(serde_json::json!({
            "log": "installed",
            "checked_seconds_ago": [[10,60],[61,null]],
            "region_now": {"x":2, "y":2, "w":1, "h":1}
        })) else {
            return;
        };
        let mut settings = ViewSettings::default();
        settings.post.enabled = false;
        for zoom in [1., 2.] {
            let camera = ViewCamera::new([-32., -32.], zoom, [256., 256.]);
            settings.sync_overlay = false;
            renderer.renderer.apply(&settings);
            let base = renderer.render(256, 256, &camera).unwrap();
            settings.sync_overlay = true;
            renderer.renderer.apply(&settings);
            let marked = renderer.render(256, 256, &camera).unwrap();
            for (cx, cy, color, line, fill) in [
                (0., 0., [0.10, 0.68, 0.24], 0.7, 0.22),
                (0., 1., [0.95, 0.68, 0.08], 0.7, 0.22),
                (1., 0., [0.22, 0.36, 0.51], 0.5, 0.18),
                (1., 1., [0.40, 0.40, 0.40], 0.3, 0.08),
            ] {
                let [x, y] = camera.world_to_screen([-64. + cx * 32., -48. + cy * 32.]);
                for (offset, alpha) in [(0, line), (1, fill)] {
                    let i = (y as usize * 256 + x as usize + offset) * 4;
                    for (channel, tint) in color.into_iter().enumerate() {
                        let original = srgb_to_linear(base[i + channel]);
                        let expected = original * (1. - alpha) + tint * alpha;
                        let actual = srgb_to_linear(marked[i + channel]);
                        assert!(
                            (actual - expected).abs() < 0.012,
                            "cell ({cx},{cy}), zoom {zoom}, x+{offset}, channel {channel}: {actual} vs {expected}"
                        );
                    }
                }
            }
        }
    }

    fn srgb_to_linear(channel: u8) -> f32 {
        let v = f32::from(channel) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
}
