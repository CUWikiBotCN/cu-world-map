//! Size limits and camera geometry shared by image export and its tests.
use crate::ViewCamera;
use serde::Serialize;

pub(crate) const BLOOM_LEVELS: u32 = 4;
const BLOOM_GRID: u32 = 1 << BLOOM_LEVELS;
// Four texels per blur direction at each scale, plus down/up sampling footprints.
const BLOOM_HALO: u32 = 8 * BLOOM_GRID;
const FULL_TILE_SIDE: u32 = 1024;
const MAX_RGBA: u64 = 512 * 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPlan {
    pub width: u32,
    pub height: u32,
    // JS consumes this as a Number. All permitted sizes are exactly representable.
    pub rgba_bytes: f64,
    pub tiles: u32,
    pub reason: Option<&'static str>,
    #[serde(skip)]
    tile_side: u32,
    #[serde(skip)]
    bloom: bool,
    #[serde(skip)]
    pub camera: ViewCamera,
    #[serde(skip)]
    pub full: bool,
}

#[derive(Debug)]
pub struct ExportTile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub crop: [u32; 2],
    pub camera: ViewCamera,
}

impl ExportPlan {
    pub fn new(
        scope: &str,
        scale: u32,
        view: ViewCamera,
        layer_size: [u32; 2],
        max_dimension: u32,
        max_buffer: u64,
    ) -> Self {
        let full = scope == "full";
        let [base_width, base_height] = if full {
            layer_size.map(|cells| cells.saturating_mul(8))
        } else {
            view.viewport.map(|axis| axis.round() as u32)
        };
        let width = base_width.saturating_mul(scale);
        let height = base_height.saturating_mul(scale);
        let bytes = u64::from(width)
            .saturating_mul(height.into())
            .saturating_mul(4);
        let tile_side = if full {
            FULL_TILE_SIDE
        } else {
            width.max(height).max(1)
        };
        let stride = u64::from(width.min(tile_side)) * 4;
        let readback = (stride.next_multiple_of(256)).saturating_mul(height.min(tile_side).into());
        let reason = if !matches!(scope, "full" | "view") || !matches!(scale, 1 | 2 | 4) {
            Some("invalid")
        } else if full && scale != 1 {
            Some("full-scale")
        } else if width == 0 || height == 0 || width > max_dimension || height > max_dimension {
            Some("dimensions")
        } else if bytes > MAX_RGBA || readback > max_buffer {
            Some("memory")
        } else {
            None
        };
        Self {
            width,
            height,
            rgba_bytes: bytes as f64,
            reason,
            tile_side,
            bloom: true,
            full,
            tiles: if reason.is_some() {
                0
            } else {
                width.div_ceil(tile_side) * height.div_ceil(tile_side)
            },
            camera: ViewCamera::new(
                if full { [0., 0.] } else { view.center },
                if full {
                    8.
                } else {
                    view.pixels_per_unit * scale as f32
                },
                [width as f32, height as f32],
            ),
        }
    }

    pub fn with_bloom(mut self, enabled: bool) -> Self {
        self.bloom = enabled;
        self
    }

    pub fn tile(&self, index: u32) -> Option<ExportTile> {
        if index >= self.tiles {
            return None;
        }
        let cols = self.width.div_ceil(self.tile_side);
        let x = (index % cols) * self.tile_side;
        let y = (index / cols) * self.tile_side;
        let width = self.tile_side.min(self.width - x);
        let height = self.tile_side.min(self.height - y);
        Some(ExportTile::new(
            &self.camera,
            x,
            y,
            width,
            height,
            self.full && self.bloom,
        ))
    }
}

impl ExportTile {
    pub(crate) fn new(
        camera: &ViewCamera,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        bloom: bool,
    ) -> Self {
        let (halo, grid) = if bloom {
            (BLOOM_HALO, BLOOM_GRID)
        } else {
            (1, 1)
        };
        let left = x.saturating_sub(halo) / grid * grid;
        let top = y.saturating_sub(halo) / grid * grid;
        let right = (x + width + halo)
            .next_multiple_of(grid)
            .min(camera.viewport[0] as u32);
        let bottom = (y + height + halo)
            .next_multiple_of(grid)
            .min(camera.viewport[1] as u32);
        let center =
            camera.screen_to_world([(left + right) as f32 * 0.5, (top + bottom) as f32 * 0.5]);
        Self {
            x,
            y,
            width,
            height,
            crop: [x - left, y - top],
            camera: ViewCamera::new(
                center,
                camera.pixels_per_unit,
                [(right - left) as f32, (bottom - top) as f32],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plan(scope: &str, scale: u32) -> ExportPlan {
        ExportPlan::new(
            scope,
            scale,
            ViewCamera::new([3., -2.], 7., [803., 479.]),
            [260, 133],
            8192,
            256 << 20,
        )
    }
    #[test]
    fn magnification_preserves_the_current_world_rect() {
        assert_eq!(
            plan("view", 4).camera.visible_rect(),
            plan("view", 1).camera.visible_rect()
        );
        assert_eq!(plan("view", 4).tiles, 1);
    }
    #[test]
    fn full_tiles_cover_every_pixel_once_with_aligned_halos() {
        let plan = plan("full", 1);
        assert_eq!((plan.width, plan.height, plan.tiles), (2080, 1064, 6));
        let mut area = 0;
        for i in 0..plan.tiles {
            let t = plan.tile(i).unwrap();
            area += t.width * t.height;
            for p in [[0.5, 0.5], [t.width as f32 - 0.5, t.height as f32 - 0.5]] {
                assert_eq!(
                    t.camera
                        .screen_to_world([p[0] + t.crop[0] as f32, p[1] + t.crop[1] as f32]),
                    plan.camera
                        .screen_to_world([p[0] + t.x as f32, p[1] + t.y as f32])
                );
            }
        }
        assert_eq!(area, plan.width * plan.height);
        assert_eq!(plan.tile(1).unwrap().camera.viewport[0], 1184.);
        assert!(plan.tile(plan.tiles).is_none());
    }
    #[test]
    fn disabled_sizes_report_the_cause_before_allocating() {
        assert_eq!(plan("full", 2).reason, Some("full-scale"));
        for (side, limit, buffer, reason) in [
            (8193, 8192, u64::MAX, "dimensions"),
            (12000, 16384, u64::MAX, "memory"),
            (5001, 8192, 100_000_000, "memory"),
        ] {
            let camera = ViewCamera::new([0.; 2], 1., [side as f32; 2]);
            let plan = ExportPlan::new("view", 1, camera, [1; 2], limit, buffer);
            assert_eq!(plan.reason, Some(reason));
            assert_eq!(plan.tiles, 0);
        }
    }
}
