/// Maps world units (y up) to CSS pixels (y down) for a canvas of a given size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewCamera {
    pub center: [f32; 2],
    pub pixels_per_unit: f32,
    pub viewport: [f32; 2],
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
