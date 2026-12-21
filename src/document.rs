//! CPU raster storage. Coordinates are document pixels, independent of the UI.
pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 720;
pub type Pixel = [u8; 4];
pub type Point = (u32, u32);

struct Layer {
    name: String,
    pixels: Vec<Pixel>,
}

pub struct Document {
    layers: Vec<Layer>,
    active: usize,
    dirty: Option<Region>,
}

/// Inclusive bounds of pixels to composite and upload.
#[derive(Debug, PartialEq)]
pub struct Region {
    pub min: [usize; 2],
    pub max: [usize; 2],
}

impl Region {
    pub fn size(&self) -> [usize; 2] {
        [self.max[0] - self.min[0] + 1, self.max[1] - self.min[1] + 1]
    }
}

impl Default for Document {
    fn default() -> Self {
        Self {
            layers: vec![Layer {
                name: "Background".into(),
                pixels: vec![[255; 4]; WIDTH * HEIGHT],
            }],
            active: 0,
            dirty: Some(Region {
                min: [0, 0],
                max: [WIDTH - 1, HEIGHT - 1],
            }),
        }
    }
}

impl Document {
    pub fn layer_name(&self) -> &str {
        &self.layers[self.active].name
    }

    /// Bresenham interpolation keeps even a one-pixel stroke connected.
    pub fn line(&mut self, from: Point, to: Point, diameter: u32, color: Pixel) {
        let (mut x, mut y) = (from.0 as i32, from.1 as i32);
        let (tx, ty) = (to.0 as i32, to.1 as i32);
        let dx = (tx - x).abs();
        let dy = -(ty - y).abs();
        let mut error = dx + dy;
        loop {
            self.stamp(x, y, diameter as i32, color);
            if (x, y) == (tx, ty) {
                break;
            }
            let twice = 2 * error;
            if twice >= dy {
                error += dy;
                x += (tx - x).signum();
            }
            if twice <= dx {
                error += dx;
                y += (ty - y).signum();
            }
        }
    }

    fn stamp(&mut self, x: i32, y: i32, d: i32, color: Pixel) {
        let left = x - d / 2;
        let top = y - d / 2;
        let min = [left.max(0) as usize, top.max(0) as usize];
        let max = [
            (left + d - 1).min(WIDTH as i32 - 1) as usize,
            (top + d - 1).min(HEIGHT as i32 - 1) as usize,
        ];
        let dirty = self.dirty.get_or_insert(Region { min, max });
        for axis in 0..2 {
            dirty.min[axis] = dirty.min[axis].min(min[axis]);
            dirty.max[axis] = dirty.max[axis].max(max[axis]);
        }
        let pixels = &mut self.layers[self.active].pixels;
        for row in min[1]..=max[1] {
            for col in min[0]..=max[0] {
                // Doubled pixel centers handle even and odd diameters identically.
                let dx = 2 * (col as i32 - left) + 1 - d;
                let dy = 2 * (row as i32 - top) + 1 - d;
                if dx * dx + dy * dy <= d * d {
                    pixels[row * WIDTH + col] = color;
                }
            }
        }
    }

    /// Source-over on a white display matte. Erasing leaves transparent pixels
    /// in storage, so lower layers show through when present.
    pub fn take_update(&mut self) -> Option<(Region, Vec<u8>)> {
        let area = self.dirty.take()?;
        let [w, h] = area.size();
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in area.min[1]..=area.max[1] {
            for x in area.min[0]..=area.max[0] {
                let mut out = [255u8; 4];
                for layer in &self.layers {
                    let src = layer.pixels[y * WIDTH + x];
                    match src[3] {
                        0 => {}
                        255 => out = src,
                        alpha => {
                            let a = u32::from(alpha);
                            for i in 0..3 {
                                out[i] =
                                    ((u32::from(src[i]) * a + u32::from(out[i]) * (255 - a) + 127)
                                        / 255) as u8;
                            }
                        }
                    }
                }
                rgba.extend_from_slice(&out);
            }
        }
        Some((area, rgba))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RED: Pixel = [255, 0, 0, 255];

    #[test]
    fn connected_in_all_directions() {
        for end in [(0, 0), (10, 0), (20, 8), (0, 19), (19, 20), (10, 10)] {
            let mut doc = Document::default();
            doc.line((10, 10), end, 1, RED);
            let pixels = &doc.layers[0].pixels;
            assert_eq!(pixels[10 * WIDTH + 10], RED);
            assert_eq!(pixels[end.1 as usize * WIDTH + end.0 as usize], RED);
            assert_eq!(
                pixels.iter().filter(|&&p| p == RED).count(),
                (end.0.abs_diff(10).max(end.1.abs_diff(10)) + 1) as usize
            );
        }
    }

    #[test]
    fn edge_clipping_and_partial_updates() {
        let mut doc = Document {
            dirty: None,
            ..Default::default()
        };
        doc.line((0, 0), (0, 0), 3, RED);
        doc.line((4, 1), (4, 1), 2, RED);
        let (area, data) = doc.take_update().unwrap();
        assert_eq!(
            area,
            Region {
                min: [0, 0],
                max: [4, 1]
            }
        );
        assert_eq!(data.len(), 40);
        assert_eq!(
            data.as_chunks::<4>()
                .0
                .iter()
                .filter(|p| **p == RED)
                .count(),
            8
        );
        assert!(doc.take_update().is_none());
        doc.line((1279, 719), (1279, 719), 64, RED);
        assert_eq!(doc.take_update().unwrap().0.max, [1279, 719]);
    }

    #[test]
    fn erase_reveals_lower_layer_without_modifying_it() {
        let mut doc = Document {
            dirty: None,
            ..Default::default()
        };
        doc.line((0, 0), (1, 0), 1, RED);
        doc.layers.push(Layer {
            name: "Top".into(),
            pixels: vec![[0; 4]; WIDTH * HEIGHT],
        });
        doc.active = 1;
        doc.line((0, 0), (1, 0), 1, [0, 0, 255, 128]);
        doc.line((0, 0), (0, 0), 1, [0; 4]);
        assert_eq!(
            doc.take_update().unwrap().1,
            [255, 0, 0, 255, 127, 0, 128, 255]
        );
        assert_eq!(doc.layers[0].pixels[1], RED);
    }
}
