use eframe::egui::{Pos2, Rect, Vec2, vec2};

/// Document pixels are independent of window size and desktop scaling.
#[cfg(test)]
const SIZE: Vec2 = vec2(
    crate::document::WIDTH as f32,
    crate::document::HEIGHT as f32,
);

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Zoom {
    #[default]
    Fit,
    Percent(u16),
}

impl Zoom {
    pub fn display_size(self, dimensions: Vec2, available: Vec2, pixels_per_point: f32) -> Vec2 {
        match self {
            Self::Fit => {
                // Keep the limiting dimension exact to avoid scrollbars from rounding.
                let ratio = dimensions.x / dimensions.y;
                if available.x <= available.y * ratio {
                    vec2(available.x, (available.x / ratio).min(available.y))
                } else {
                    vec2(available.y * ratio, available.y)
                }
            }
            Self::Percent(value) => dimensions * (value as f32 / (100.0 * pixels_per_point)),
        }
    }
}

pub fn pixel_at(dimensions: Vec2, canvas: Rect, pointer: Pos2) -> Option<(u32, u32)> {
    let relative = pointer - canvas.min;
    if relative.x < 0.0
        || relative.y < 0.0
        || relative.x >= canvas.width()
        || relative.y >= canvas.height()
    {
        return None;
    }
    Some(pixel_index(
        relative / canvas.size() * dimensions,
        dimensions,
    ))
}

fn pixel_index(pixel: Vec2, dimensions: Vec2) -> (u32, u32) {
    (
        (pixel.x as u32).min(dimensions.x as u32 - 1),
        (pixel.y as u32).min(dimensions.y as u32 - 1),
    )
}

/// Clamp drag endpoints to the last visible pixel, including the far edge.
pub fn clamped_pixel(dimensions: Vec2, paper: Rect, bounds: Rect, pos: Pos2) -> (u32, u32) {
    let relative = bounds.clamp(pos).min(eframe::egui::pos2(
        bounds.max.x.next_down(),
        bounds.max.y.next_down(),
    )) - paper.min;
    pixel_index(relative / paper.size() * dimensions, dimensions)
}

/// Clip a pointer segment, including a fast drag with both endpoints outside.
pub fn clip_segment(bounds: Rect, a: Pos2, b: Pos2) -> Option<(Pos2, Pos2)> {
    let d = b - a;
    let (mut first, mut last) = (0_f32, 1_f32);
    for axis in 0..2 {
        if d[axis] == 0. {
            if a[axis] < bounds.min[axis] || a[axis] >= bounds.max[axis] {
                return None;
            }
        } else {
            let t0 = (bounds.min[axis] - a[axis]) / d[axis];
            let t1 = (bounds.max[axis] - a[axis]) / d[axis];
            first = first.max(t0.min(t1));
            last = last.min(t0.max(t1));
            if first > last {
                return None;
            }
        }
    }
    Some((a + d * first, a + d * last))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn fit_preserves_aspect_and_stays_in_bounds() {
        for space in [vec2(300., 600.), vec2(1600., 400.), SIZE] {
            let scaled = Zoom::Fit.display_size(SIZE, space, 1.);
            assert!((scaled.x / scaled.y - SIZE.x / SIZE.y).abs() < 1e-6);
            assert!(scaled.x <= space.x && scaled.y <= space.y);
            assert!(scaled.x == space.x || scaled.y == space.y);
        }
    }

    #[test]
    fn actual_size_uses_physical_pixels() {
        assert_eq!(Zoom::Percent(100).display_size(SIZE, SIZE, 2.), SIZE * 0.5);
    }

    #[test]
    fn hit_testing_accounts_for_scroll_and_excludes_far_edges() {
        let rect = Rect::from_min_size(pos2(-20., 50.), SIZE * 0.5);
        assert_eq!(pixel_at(SIZE, rect, rect.min), Some((0, 0)));
        assert_eq!(pixel_at(SIZE, rect, rect.center()), Some((640, 360)));
        assert_eq!(pixel_at(SIZE, rect, pos2(619.9, 409.9)), Some((1279, 719)));
        assert_eq!(pixel_at(SIZE, rect, rect.right_top()), None);
        assert_eq!(pixel_at(SIZE, rect, rect.left_bottom()), None);
        assert_eq!(pixel_at(SIZE, rect, pos2(-21., 50.)), None);
    }
}
