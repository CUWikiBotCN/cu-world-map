/// Maps world units (y up) to CSS pixels (y down) for a canvas of a given size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewCamera {
    pub center: [f32; 2],
    pub pixels_per_unit: f32,
    pub viewport: [f32; 2],
}

/// Unobstructed part of the canvas at the last explicit navigation command.
/// Fractions keep CSS coordinates independent of the backing texture's pixel density.
#[derive(Clone, Copy)]
pub struct NavigationFrame {
    center: [f32; 2],
    size: [f32; 2],
}

impl NavigationFrame {
    pub const FULL: Self = Self {
        center: [0.5; 2],
        size: [1.0; 2],
    };

    pub fn from_edges(left: f32, top: f32, right: f32, bottom: f32) -> Option<Self> {
        if ![left, top, right, bottom]
            .iter()
            .all(|v| (0.0..=1.0).contains(v))
            || right <= left
            || bottom <= top
        {
            return None;
        }
        Some(Self {
            center: [(left + right) * 0.5, (top + bottom) * 0.5],
            size: [right - left, bottom - top],
        })
    }

    pub fn fit_scale(self, camera: &ViewCamera, half_width: f32, half_height: f32) -> f32 {
        (camera.viewport[0] * self.size[0] / (2.0 * half_width + 8.0))
            .min(camera.viewport[1] * self.size[1] / (2.0 * half_height + 8.0))
    }

    fn center_offset(self, camera: &ViewCamera) -> [f32; 2] {
        [
            (0.5 - self.center[0]) * camera.viewport[0] / camera.pixels_per_unit,
            (self.center[1] - 0.5) * camera.viewport[1] / camera.pixels_per_unit,
        ]
    }

    pub fn place(self, camera: &mut ViewCamera, target: [f32; 2]) {
        let offset = self.center_offset(camera);
        camera.center = [target[0] + offset[0], target[1] + offset[1]];
    }

    pub fn clamp(self, camera: &mut ViewCamera, half_width: f32, half_height: f32) {
        // Limit the world point at the navigation frame's center, including at map edges.
        let [x, y] = self.center_offset(camera);
        camera.center[0] = camera.center[0].clamp(x - half_width, x + half_width);
        camera.center[1] = camera.center[1].clamp(y - half_height, y + half_height);
    }
}

impl ViewCamera {
    pub fn new(center: [f32; 2], pixels_per_unit: f32, viewport: [f32; 2]) -> Self {
        Self {
            center,
            pixels_per_unit,
            viewport,
        }
    }

    pub fn world_to_screen(&self, world: [f32; 2]) -> [f32; 2] {
        [
            (world[0] - self.center[0]) * self.pixels_per_unit + self.viewport[0] * 0.5,
            self.viewport[1] * 0.5 - (world[1] - self.center[1]) * self.pixels_per_unit,
        ]
    }

    pub fn screen_to_world(&self, screen: [f32; 2]) -> [f32; 2] {
        [
            (screen[0] - self.viewport[0] * 0.5) / self.pixels_per_unit + self.center[0],
            self.center[1] - (screen[1] - self.viewport[1] * 0.5) / self.pixels_per_unit,
        ]
    }

    /// World-space rectangle covered by the viewport, as `[min_x, min_y, max_x, max_y]`.
    pub fn visible_rect(&self) -> [f32; 4] {
        let half = [
            self.viewport[0] * 0.5 / self.pixels_per_unit,
            self.viewport[1] * 0.5 / self.pixels_per_unit,
        ];
        [
            self.center[0] - half[0],
            self.center[1] - half[1],
            self.center[0] + half[0],
            self.center[1] + half[1],
        ]
    }

    /// Keep the camera inside `[-half_width, half_width] x [-half_height, half_height]`.
    pub fn clamp_center(&mut self, half_width: f32, half_height: f32) {
        self.center[0] = self.center[0].clamp(-half_width, half_width);
        self.center[1] = self.center[1].clamp(-half_height, half_height);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_keeps_all_four_corners_inside_an_offset_frame() {
        let frame = NavigationFrame::from_edges(0.2, 0.05, 0.7, 0.35).unwrap();
        let mut camera = ViewCamera::new([0.0; 2], 8.0, [800.0, 600.0]);
        camera.pixels_per_unit = frame.fit_scale(&camera, 64.0, 64.0);
        frame.place(&mut camera, [0.0; 2]);
        frame.clamp(&mut camera, 64.0, 64.0);
        for x in [-64.0, 64.0] {
            for y in [-64.0, 64.0] {
                let [sx, sy] = camera.world_to_screen([x, y]);
                assert!((160.0..560.0).contains(&sx) && (30.0..210.0).contains(&sy));
            }
        }
    }

    #[test]
    fn focus_at_map_edge_survives_navigation_clamp() {
        let frame = NavigationFrame::from_edges(0.0, 0.0, 0.5, 0.5).unwrap();
        let mut camera = ViewCamera::new([0.0; 2], 8.0, [800.0, 600.0]);
        frame.place(&mut camera, [64.0, -64.0]);
        frame.clamp(&mut camera, 64.0, 64.0);
        assert_eq!(camera.screen_to_world([200.0, 150.0]), [64.0, -64.0]);
    }

    #[test]
    fn screen_and_world_round_trip() {
        let camera = ViewCamera::new([12.5, -7.25], 8.0, [1280.0, 720.0]);
        for point in [[0.5, 0.5], [-63.5, 63.5], [40.0, -5.5]] {
            let screen = camera.world_to_screen(point);
            let back = camera.screen_to_world(screen);
            assert!((back[0] - point[0]).abs() < 1e-4, "{back:?}");
            assert!((back[1] - point[1]).abs() < 1e-4, "{back:?}");
        }
    }

    #[test]
    fn center_maps_to_viewport_center() {
        let camera = ViewCamera::new([3.0, 4.0], 2.0, [100.0, 50.0]);
        assert_eq!(camera.world_to_screen([3.0, 4.0]), [50.0, 25.0]);
        assert_eq!(camera.screen_to_world([50.0, 25.0]), [3.0, 4.0]);
    }

    #[test]
    fn visible_rect_has_viewport_aspect() {
        let camera = ViewCamera::new([0.0, 0.0], 10.0, [800.0, 600.0]);
        let rect = camera.visible_rect();
        assert_eq!(rect, [-40.0, -30.0, 40.0, 30.0]);
    }
}
