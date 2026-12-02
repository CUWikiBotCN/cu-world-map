//! GPU submission finishes before returning to JS. Readback owns its buffer, so a
//! pending Promise never holds a mutable wasm-bindgen borrow on the live viewer.
use super::{MapViewer, to_js};
use cu_world_map_render::export::{ExportPlan, ExportTile};
use js_sys::{Object, Promise, Reflect, Uint8Array};
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
impl MapViewer {
    #[wasm_bindgen(js_name = exportPlan)]
    pub fn export_plan(&self, scope: &str, scale: u32) -> Result<JsValue, JsValue> {
        self.plan_image(scope, scale)
            .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = exportTile)]
    pub fn export_tile(&mut self, scope: &str, scale: u32, index: u32) -> Result<Promise, JsValue> {
        let plan = self.plan_image(scope, scale);
        if let Some(reason) = plan.reason {
            return Err(to_js(reason));
        }
        let tile = plan
            .tile(index)
            .ok_or_else(|| to_js("invalid tile index"))?;
        let bgra = match self.render_format {
            wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm => true,
            wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Rgba8Unorm => false,
            _ => return Err(to_js("unsupported export texture format")),
        };
        let oom_scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let [width, height] = tile.camera.viewport.map(|v| v as u32);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("image export"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.render_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let stride = (tile.width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("image export readback"),
            size: u64::from(stride) * u64::from(tile.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let target = texture.create_view(&Default::default());
        if plan.full {
            self.renderer
                .draw_full_tile(&mut encoder, &target, &tile.camera, &plan.camera);
        } else {
            self.renderer.draw(&mut encoder, &target, &tile.camera);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: tile.crop[0],
                    y: tile.crop[1],
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: tile.width,
                height: tile.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let allocation = oom_scope.pop();
        Ok(wasm_bindgen_futures::future_to_promise(async move {
            if let Some(error) = allocation.await {
                return Err(to_js(error));
            }
            let mapped = Promise::new(&mut |resolve, reject| {
                readback
                    .slice(..)
                    .map_async(wgpu::MapMode::Read, move |result| {
                        match result {
                            Ok(()) => resolve.call0(&JsValue::UNDEFINED),
                            Err(error) => reject.call1(&JsValue::UNDEFINED, &to_js(error)),
                        }
                        .ok();
                    });
            });
            wasm_bindgen_futures::JsFuture::from(mapped).await?;
            let data = readback.slice(..).get_mapped_range().map_err(to_js)?;
            let rgba = copy_rgba(data.as_uint8array(), &tile, stride, bgra);
            drop(data);
            readback.unmap();
            let result = Object::new();
            for (key, value) in [
                ("x", tile.x),
                ("y", tile.y),
                ("width", tile.width),
                ("height", tile.height),
            ] {
                Reflect::set(&result, &key.into(), &value.into())?;
            }
            Reflect::set(&result, &"rgba".into(), &rgba)?;
            Ok(result.into())
        }))
    }
}

impl MapViewer {
    fn plan_image(&self, scope: &str, scale: u32) -> ExportPlan {
        let limits = self.device.limits();
        ExportPlan::new(
            scope,
            scale,
            self.camera,
            self.layer_size,
            limits.max_texture_dimension_2d,
            limits.max_buffer_size,
        )
        .with_bloom(self.renderer.bloom_enabled())
    }
}

fn copy_rgba(mapped: &Uint8Array, tile: &ExportTile, stride: u32, bgra: bool) -> Uint8Array {
    let width_bytes = tile.width * 4;
    if !bgra && width_bytes == stride {
        return mapped.slice(0, width_bytes * tile.height);
    }
    let result = Uint8Array::new_with_length(width_bytes * tile.height);
    let mut row = vec![0u8; if bgra { width_bytes as usize } else { 0 }];
    for y in 0..tile.height {
        let source = mapped.subarray(y * stride, y * stride + width_bytes);
        if bgra {
            source.copy_to(&mut row);
            for pixel in row.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            result
                .subarray(y * width_bytes, (y + 1) * width_bytes)
                .copy_from(&row);
        } else {
            result.set(&source, y * width_bytes);
        }
    }
    result
}
