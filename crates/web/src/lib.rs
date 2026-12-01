#![cfg(target_arch = "wasm32")]

mod export;
mod scene_transfer;

use cu_world_map_core::{Export, GroupRegistry};
use cu_world_map_render::camera::NavigationFrame;
use cu_world_map_render::scene::{
    Scene, SceneOptions, SceneStats, build_scene_profiled, build_scene_with_options,
};
use cu_world_map_render::{Renderer, ViewCamera};
use scene_transfer::ViewerMetadata;
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// Route Rust panics to the browser console instead of an opaque wasm trap.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn performance_now() -> f64;

    #[wasm_bindgen(js_namespace = performance, js_name = mark)]
    fn performance_mark(name: &str);

    #[wasm_bindgen(js_namespace = performance, js_name = measure)]
    fn performance_measure(name: &str, start: &str);
}

#[wasm_bindgen]
pub struct CuExport {
    inner: Export,
    groups: GroupRegistry,
}

#[wasm_bindgen]
impl CuExport {
    #[wasm_bindgen(js_name = "openZip")]
    pub fn open_zip(bytes: &[u8]) -> Result<CuExport, JsValue> {
        Export::open_zip(bytes)
            .map(|inner| Self {
                inner,
                groups: GroupRegistry::embedded(),
            })
            .map_err(to_js)
    }

    /// Replace the player-facing object grouping rules before building the scene.
    #[wasm_bindgen(js_name = "setGroupConfig")]
    pub fn set_group_config(&mut self, json: &str) -> Result<(), JsValue> {
        self.groups = GroupRegistry::parse(json).map_err(to_js)?;
        Ok(())
    }

    #[wasm_bindgen(js_name = "summary")]
    pub fn summary(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(self.inner.summary()).map_err(to_js)
    }

    /// Index the original records by the IDs from the parsed document. JS decodes only the selected row.
    #[wasm_bindgen(js_name = objectRows)]
    pub fn object_rows(&self) -> Result<js_sys::Array, JsValue> {
        let bytes = self.inner.read_file("objects.jsonl").map_err(to_js)?;
        let objects = self.inner.document().objects.as_ref().map_err(to_js)?;
        let mut ids = objects.iter();
        let mut name_refs = std::collections::BTreeMap::new();
        let mut ranges = std::collections::BTreeMap::new();
        let mut start = 0;
        for line in bytes.split_inclusive(|&c| c == b'\n') {
            if !line.iter().all(u8::is_ascii_whitespace) {
                let object = ids
                    .next()
                    .ok_or_else(|| to_js("object row index mismatch"))?;
                if let Some(reference) = &object.name_ref {
                    name_refs.insert(object.id, (&object.base_name, reference));
                }
                ranges.insert(object.id, [start, line.len()]);
            }
            start += line.len();
        }
        let out = js_sys::Array::new();
        out.push(&js_sys::Uint8Array::from(bytes.as_slice()));
        out.push(&serde_wasm_bindgen::to_value(&ranges)?);
        out.push(&serde_wasm_bindgen::to_value(&name_refs)?);
        Ok(out)
    }

    #[wasm_bindgen(js_name = fileBytes)]
    pub fn file_bytes(&self, path: &str) -> Result<Option<Vec<u8>>, JsValue> {
        if !self.inner.contains_file(path) {
            return Ok(None);
        }
        self.inner.read_file(path).map(Some).map_err(to_js)
    }
    /// Build the scene without a GPU and return per-phase timings in milliseconds.
    /// Diagnostic only: the scene is dropped afterwards.
    #[wasm_bindgen(js_name = "profileScene")]
    pub fn profile_scene(&self) -> Result<JsValue, JsValue> {
        let (_, phases) =
            build_scene_profiled(&self.inner, &self.groups, &performance_now).map_err(to_js)?;
        let phases: Vec<(String, f64)> = phases
            .into_iter()
            .map(|(phase, ms)| (phase.to_owned(), ms))
            .collect();
        serde_wasm_bindgen::to_value(&phases).map_err(to_js)
    }

    #[wasm_bindgen(js_name = buildScene)]
    pub fn build_scene(&self, settle: bool) -> Result<WorkerScene, JsValue> {
        let scene = build_scene_with_options(&self.inner, &self.groups, SceneOptions { settle })
            .map_err(to_js)?;
        let world = self.inner.world();
        let viewer = ViewerMetadata {
            focus: world
                .camera
                .as_ref()
                .map(|camera| [camera.position[0], camera.position[1]])
                .unwrap_or([0.0, 0.0]),
            chunk_size: world.size.chunk_size.max(1),
            chunk_cols: world.size.chunk_width,
            chunk_rows: world.size.chunk_height,
        };
        Ok(WorkerScene { scene, viewer })
    }
}

#[wasm_bindgen]
pub struct WorkerScene {
    scene: Scene,
    viewer: ViewerMetadata,
}

#[wasm_bindgen]
impl WorkerScene {
    #[wasm_bindgen(js_name = spriteRegions)]
    pub fn sprite_regions(&self) -> Result<JsValue, JsValue> {
        Ok(serde_wasm_bindgen::to_value(&self.scene.sprite_regions)?)
    }

    pub fn pack(self) -> Result<js_sys::Array, JsValue> {
        scene_transfer::pack(&self.scene, self.viewer)
    }
}

#[wasm_bindgen(js_name = wasmMemoryBytes)]
pub fn wasm_memory_bytes() -> f64 {
    core::arch::wasm32::memory_size(0) as f64 * 65_536.0
}

#[wasm_bindgen(js_name = createViewerFromSceneParts)]
pub async fn create_viewer_from_scene_parts(
    header: JsValue,
    buffers: js_sys::Array,
    canvas: web_sys::HtmlCanvasElement,
    width: u32,
    height: u32,
) -> Result<MapViewer, JsValue> {
    performance_mark("cu.viewer.unpack:start");
    let (scene, viewer) = scene_transfer::unpack(header, buffers)?;
    performance_measure("cu.viewer.unpack", "cu.viewer.unpack:start");
    MapViewer::create(scene, viewer, canvas, width.max(1), height.max(1))
        .await
        .map_err(to_js)
}

#[wasm_bindgen]
pub enum DrawOutcome {
    Presented,
    Reconfigured,
    Timeout,
    Occluded,
    Validation,
}

#[wasm_bindgen]
pub struct MapViewer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    render_format: wgpu::TextureFormat,
    renderer: Renderer,
    camera: ViewCamera,
    navigation: NavigationFrame,
    focus: [f32; 2],
    layer_size: [u32; 2],
    half_width: f32,
    half_height: f32,
    chunk_size: u32,
    chunk_cols: u32,
    chunk_rows: u32,
    settings: cu_world_map_core::ViewSettings,
    scene: SceneStats,
}

/// GPU resources ready to install. The current renderer remains usable during validation.
#[wasm_bindgen]
pub struct PreparedScene {
    renderer: Renderer,
    viewer: ViewerMetadata,
    size: [u32; 2],
    half: [f32; 2],
    stats: SceneStats,
}

impl PreparedScene {
    fn new(renderer: Renderer, scene: Scene, viewer: ViewerMetadata) -> Self {
        Self {
            renderer,
            viewer,
            size: [scene.width, scene.height],
            half: [scene.half_width, scene.half_height],
            stats: scene.stats,
        }
    }
}

fn upload_renderer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &Scene,
    format: wgpu::TextureFormat,
) -> (Renderer, impl Future<Output = Result<(), String>> + use<>) {
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let renderer = Renderer::new(device, queue, scene, format);
    // Pop both scopes before yielding so subsequent draws always own their errors.
    let validated = validation.pop();
    let allocated = memory.pop();
    (renderer, async move {
        let validation_error = validated.await;
        let memory_error = allocated.await;
        match validation_error.or(memory_error) {
            Some(error) => Err(error.to_string()),
            None => Ok(()),
        }
    })
}

#[derive(Serialize)]
struct ViewerStats {
    camera: [f32; 2],
    pixels_per_unit: f32,
    visible_chunks: u32,
    chunk_total: u32,
    lighting_available: bool,
    lighting_enabled: bool,
    wasm_memory_bytes: u64,
    gpu_buffer_bytes: f64,
    scene: SceneStats,
}

impl MapViewer {
    async fn create(
        scene: Scene,
        viewer: ViewerMetadata,
        canvas: web_sys::HtmlCanvasElement,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let half_width = scene.half_width;
        let half_height = scene.half_height;
        let ViewerMetadata {
            focus,
            chunk_size,
            chunk_cols,
            chunk_rows,
        } = viewer;

        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|error| format!("WebGPU surface: {error}"))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|error| format!("WebGPU adapter: {error}"))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("cu-world-map"),
                ..Default::default()
            })
            .await
            .map_err(|error| format!("WebGPU device: {error}"))?;

        let caps = surface.get_capabilities(&adapter);
        let preferred = caps
            .formats
            .first()
            .copied()
            .ok_or("the canvas does not support any WebGPU format")?;
        let render_format = srgb_view_format(preferred).unwrap_or(preferred);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: preferred,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Opaque),
            view_formats: if render_format != preferred {
                vec![render_format]
            } else {
                vec![]
            },
        };
        surface.configure(&device, &config);
        performance_mark("cu.viewer.upload:start");
        let (renderer, uploaded) = upload_renderer(&device, &queue, &scene, render_format);
        uploaded.await?;
        performance_measure("cu.viewer.upload", "cu.viewer.upload:start");

        let mut camera = ViewCamera::new(focus, 8.0, [width as f32, height as f32]);
        camera.clamp_center(half_width, half_height);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            render_format,
            renderer,
            camera,
            navigation: NavigationFrame::FULL,
            focus,
            layer_size: [scene.width, scene.height],
            half_width,
            half_height,
            chunk_size,
            chunk_cols,
            chunk_rows,
            settings: cu_world_map_core::ViewSettings::default(),
            scene: scene.stats,
        })
    }
}

#[wasm_bindgen]
impl MapViewer {
    pub fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.config.width && height == self.config.height {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.camera.viewport = [width as f32, height as f32];
        self.clamp_camera();
    }

    /// Upload the replacement before changing the active renderer. The surface and camera stay live.
    #[wasm_bindgen(js_name = replaceSceneFromParts)]
    pub fn replace_scene_from_parts(
        &mut self,
        header: JsValue,
        buffers: js_sys::Array,
    ) -> Result<(), JsValue> {
        let (scene, viewer) = scene_transfer::unpack(header, buffers)?;
        let renderer = Renderer::new(&self.device, &self.queue, &scene, self.render_format);
        self.install_scene(PreparedScene::new(renderer, scene, viewer));
        Ok(())
    }

    #[wasm_bindgen(js_name = prepareScene)]
    pub fn prepare_scene(
        &self,
        header: JsValue,
        buffers: js_sys::Array,
    ) -> Result<js_sys::Promise, JsValue> {
        let (scene, viewer) = scene_transfer::unpack(header, buffers)?;
        let (renderer, uploaded) =
            upload_renderer(&self.device, &self.queue, &scene, self.render_format);
        let prepared = PreparedScene::new(renderer, scene, viewer);
        Ok(wasm_bindgen_futures::future_to_promise(async move {
            uploaded.await.map_err(to_js)?;
            Ok(prepared.into())
        }))
    }

    #[wasm_bindgen(js_name = installScene)]
    pub fn install_scene(&mut self, mut next: PreparedScene) {
        next.renderer.apply(&self.settings);
        self.renderer = next.renderer;
        self.focus = next.viewer.focus;
        self.layer_size = next.size;
        [self.half_width, self.half_height] = next.half;
        self.chunk_size = next.viewer.chunk_size;
        self.chunk_cols = next.viewer.chunk_cols;
        self.chunk_rows = next.viewer.chunk_rows;
        self.scene = next.stats;
        self.clamp_camera();
    }

    #[wasm_bindgen(js_name = "focusCamera")]
    pub fn focus_camera(&mut self) {
        self.frame_map(false, 0.0, 0.0, 1.0, 1.0);
    }

    pub fn fit(&mut self) {
        self.frame_map(true, 0.0, 0.0, 1.0, 1.0);
    }

    #[wasm_bindgen(js_name = "frameMap")]
    pub fn frame_map(&mut self, whole_layer: bool, left: f32, top: f32, right: f32, bottom: f32) {
        let Some(frame) = NavigationFrame::from_edges(left, top, right, bottom) else {
            return;
        };
        self.navigation = frame;
        let target = if whole_layer {
            self.camera.pixels_per_unit =
                frame.fit_scale(&self.camera, self.half_width, self.half_height);
            [0.0, 0.0]
        } else {
            self.camera.pixels_per_unit = 8.0;
            self.focus
        };
        frame.place(&mut self.camera, target);
        self.clamp_camera();
    }

    #[wasm_bindgen(js_name = locateAt)]
    pub fn locate_at(&mut self, x: f32, y: f32, left: f32, top: f32, right: f32, bottom: f32) {
        let Some(frame) = NavigationFrame::from_edges(left, top, right, bottom) else {
            return;
        };
        self.navigation = frame;
        frame.place(&mut self.camera, [x, y]);
        self.clamp_camera();
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.camera.center[0] -= dx / self.camera.pixels_per_unit;
        self.camera.center[1] += dy / self.camera.pixels_per_unit;
        self.clamp_camera();
    }

    #[wasm_bindgen(js_name = "zoomAt")]
    pub fn zoom_at(&mut self, factor: f32, x: f32, y: f32) {
        self.zoom_between(factor, x, y, x, y);
    }

    /// Keep the world point under the old midpoint anchored to the new midpoint.
    #[wasm_bindgen(js_name = "zoomBetween")]
    pub fn zoom_between(&mut self, factor: f32, x: f32, y: f32, to_x: f32, to_y: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let before = self.camera.screen_to_world([x, y]);
        let next = (self.camera.pixels_per_unit * factor)
            .clamp(self.min_pixels_per_unit(), self.max_pixels_per_unit());
        if (next - self.camera.pixels_per_unit).abs() < f32::EPSILON && x == to_x && y == to_y {
            return;
        }
        self.camera.pixels_per_unit = next;
        self.camera.center = [
            before[0] - (to_x - self.camera.viewport[0] * 0.5) / next,
            before[1] + (to_y - self.camera.viewport[1] * 0.5) / next,
        ];
        self.clamp_camera();
    }

    /// Return the block, liquid and topmost objects under a canvas pixel.
    pub fn pick(&self, x: f32, y: f32) -> Result<JsValue, JsValue> {
        let world = self.camera.screen_to_world([x, y]);
        let result = self.renderer.pick_displayed(world, true, usize::MAX);
        serde_wasm_bindgen::to_value(&result).map_err(to_js)
    }

    pub fn hover(&self, x: f32, y: f32) -> Result<JsValue, JsValue> {
        let world = self.camera.screen_to_world([x, y]);
        let result = self
            .renderer
            .pick_displayed(world, self.settings.object_hover, 1);
        serde_wasm_bindgen::to_value(&result).map_err(to_js)
    }

    pub fn zoom(&mut self, factor: f32) {
        let x = self.camera.viewport[0] * 0.5;
        let y = self.camera.viewport[1] * 0.5;
        self.zoom_at(factor, x, y);
    }

    #[wasm_bindgen(js_name = setSearchTypes)]
    pub fn set_search_types(&mut self, keys: Vec<String>) -> bool {
        self.renderer.set_search_types(&keys)
    }

    /// Apply the single UI-owned settings object. Replaces the per-control setters.
    pub fn apply(&mut self, settings: JsValue) -> Result<(), JsValue> {
        let mut settings: cu_world_map_core::ViewSettings =
            serde_wasm_bindgen::from_value(settings).map_err(to_js)?;
        settings.normalize();
        if settings == self.settings {
            return Ok(());
        }
        self.renderer.apply(&settings);
        self.settings = settings;
        Ok(())
    }

    #[wasm_bindgen(js_name = "setLayers")]
    pub fn set_layers(&mut self, world: bool, player: bool, scene: bool) {
        self.renderer.set_layers(world, player, scene);
    }

    #[wasm_bindgen(js_name = lightingAvailable)]
    pub fn lighting_available(&self) -> bool {
        self.renderer.lighting_available()
    }

    pub fn draw(&mut self) -> DrawOutcome {
        let frame = self.surface.get_current_texture();
        let texture = match frame {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return DrawOutcome::Reconfigured;
            }
            wgpu::CurrentSurfaceTexture::Timeout => return DrawOutcome::Timeout,
            wgpu::CurrentSurfaceTexture::Occluded => return DrawOutcome::Occluded,
            wgpu::CurrentSurfaceTexture::Validation => return DrawOutcome::Validation,
        };

        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.render_format),
            ..Default::default()
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("map frame"),
            });
        self.renderer.draw(&mut encoder, &view, &self.camera);
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(texture);
        DrawOutcome::Presented
    }

    pub fn stats(&self) -> Result<JsValue, JsValue> {
        let visible_chunks = self.count_visible_chunks();
        let stats = ViewerStats {
            camera: self.camera.center,
            pixels_per_unit: self.camera.pixels_per_unit,
            visible_chunks,
            chunk_total: self.chunk_cols.saturating_mul(self.chunk_rows),
            lighting_available: self.renderer.lighting_available(),
            lighting_enabled: self.renderer.lighting_enabled(),
            gpu_buffer_bytes: self.renderer.buffer_bytes() as f64,
            wasm_memory_bytes: core::arch::wasm32::memory_size(0) as u64 * 65_536,
            scene: self.scene.clone(),
        };
        let serializer = serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true);
        stats.serialize(&serializer).map_err(to_js)
    }

    fn count_visible_chunks(&self) -> u32 {
        let rect = self.camera.visible_rect();
        let margin = 4.0;
        let mut visible = 0;
        for cy in 0..self.chunk_rows {
            for cx in 0..self.chunk_cols {
                let min = [
                    cx as f32 * self.chunk_size as f32 - self.half_width,
                    cy as f32 * self.chunk_size as f32 - self.half_height,
                ];
                let max = [
                    (cx + 1) as f32 * self.chunk_size as f32 - self.half_width,
                    (cy + 1) as f32 * self.chunk_size as f32 - self.half_height,
                ];
                if max[0] >= rect[0] - margin
                    && min[0] <= rect[2] + margin
                    && max[1] >= rect[1] - margin
                    && min[1] <= rect[3] + margin
                {
                    visible += 1;
                }
            }
        }
        visible
    }

    fn min_pixels_per_unit(&self) -> f32 {
        self.navigation
            .fit_scale(&self.camera, self.half_width, self.half_height)
            * 0.5
    }

    fn clamp_camera(&mut self) {
        self.navigation
            .clamp(&mut self.camera, self.half_width, self.half_height);
    }

    fn max_pixels_per_unit(&self) -> f32 {
        64.0
    }
}

fn srgb_view_format(format: wgpu::TextureFormat) -> Option<wgpu::TextureFormat> {
    match format {
        wgpu::TextureFormat::Bgra8Unorm => Some(wgpu::TextureFormat::Bgra8UnormSrgb),
        wgpu::TextureFormat::Rgba8Unorm => Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        _ => None,
    }
}

fn to_js(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}
