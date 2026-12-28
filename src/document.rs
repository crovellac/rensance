//! CPU raster storage. Coordinates are document pixels, independent of the UI.
pub mod layers;
pub mod margins;
pub mod selection;
pub mod tools;
pub mod transform;
pub use layers::Layer;
pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 720;
pub type Pixel = [u8; 4];
pub type Point = (u32, u32);

pub struct Document {
    pub width: usize,
    pub height: usize,
    pub history: crate::history::History,
    pub layers: Vec<Layer>,
    pub active: usize,
    pub selection: Option<selection::Selection>,
    floating: Option<selection::Floating>,
    dirty: Option<Region>,
}

/// Inclusive bounds of pixels to composite and upload.
#[derive(Debug, PartialEq)]
pub struct Region {
    pub min: [usize; 2],
    pub max: [usize; 2],
}

impl Region {
    pub(crate) fn include(region: &mut Option<Self>, min: [usize; 2], max: [usize; 2]) {
        let dirty = region.get_or_insert(Region { min, max });
        for axis in 0..2 {
            dirty.min[axis] = dirty.min[axis].min(min[axis]);
            dirty.max[axis] = dirty.max[axis].max(max[axis]);
        }
    }

    pub fn size(&self) -> [usize; 2] {
        [self.max[0] - self.min[0] + 1, self.max[1] - self.min[1] + 1]
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::blank(WIDTH, HEIGHT)
    }
}

impl Document {
    pub fn apply_caption(&mut self, caption: &crate::caption::Caption) {
        caption.each(|x, y, src| {
            self.put(
                x,
                y,
                layers::over(self.pixels()[y * self.width + x], src, 100),
            );
        });
        self.history.finish();
    }
    pub fn blank(width: usize, height: usize) -> Self {
        Self::from_pixels(width, height, vec![[0; 4]; width * height])
    }

    pub fn from_pixels(width: usize, height: usize, pixels: Vec<Pixel>) -> Self {
        assert_eq!(pixels.len(), width * height);
        Self::from_layers(
            width,
            height,
            vec![Layer::new("Background".into(), pixels)],
            0,
        )
    }
    pub fn from_layers(width: usize, height: usize, layers: Vec<Layer>, active: usize) -> Self {
        Self {
            width,
            height,
            layers,
            active,
            history: Default::default(),
            selection: None,
            floating: None,
            dirty: Some(Region {
                min: [0, 0],
                max: [width - 1, height - 1],
            }),
        }
    }

    pub fn pixels(&self) -> &[Pixel] {
        &self.layers[self.active].pixels
    }

    pub fn step(&mut self, redo: bool) {
        if self.cancel_paste() {
            return;
        }
        self.history.step(
            redo,
            &mut self.layers,
            &mut self.active,
            &mut self.width,
            &mut self.dirty,
        );
        self.height = self.layers[0].pixels.len() / self.width;
        self.selection = None;
    }

    pub fn layer_name(&self) -> &str {
        &self.layers[self.active].name
    }

    pub fn line(&mut self, from: Point, to: Point, diameter: u32, color: Pixel) {
        self.place_selection();
        walk_line(from, to, |x, y| self.stamp(x, y, diameter as i32, color));
    }

    fn stamp(&mut self, x: i32, y: i32, d: i32, color: Pixel) {
        let left = x - d / 2;
        let top = y - d / 2;
        let min = [left.max(0) as usize, top.max(0) as usize];
        let max = [
            (left + d - 1).min(self.width as i32 - 1) as usize,
            (top + d - 1).min(self.height as i32 - 1) as usize,
        ];
        Region::include(&mut self.dirty, min, max);
        let pixels = &mut self.layers[self.active].pixels;
        for row in min[1]..=max[1] {
            for col in min[0]..=max[0] {
                // Doubled pixel centers handle even and odd diameters identically.
                let dx = 2 * (col as i32 - left) + 1 - d;
                let dy = 2 * (row as i32 - top) + 1 - d;
                if dx * dx + dy * dy <= d * d
                    && self.selection.as_ref().is_none_or(|s| s.contains(col, row))
                {
                    let index = row * self.width + col;
                    if pixels[index] != color {
                        self.history.record(self.active, index, pixels[index]);
                        pixels[index] = color;
                    }
                }
            }
        }
    }

    pub fn sample(&self, (x, y): Point) -> Pixel {
        self.composite_at(y as usize * self.width + x as usize)
    }

    pub fn invalidate(&mut self, region: &Region) {
        Region::include(&mut self.dirty, region.min, region.max);
    }

    pub fn take_update(&mut self) -> Option<(Region, Vec<u8>)> {
        let area = self.dirty.take()?;
        let [w, h] = area.size();
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in area.min[1]..=area.max[1] {
            for x in area.min[0]..=area.max[0] {
                let out = self.sample((x as u32, y as u32));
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
            visible: true,
            opacity: 100,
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

#[cfg(test)]
mod history_tests {
    use super::*;
    #[test]
    fn stroke_grouping_save_point_and_branching() {
        let mut doc = Document::blank(4, 2);
        let red = [255, 0, 0, 255];
        doc.line((0, 0), (2, 0), 1, red);
        doc.line((2, 0), (3, 0), 1, red);
        doc.history.finish();
        doc.history.mark_saved();
        doc.step(false);
        assert_eq!(doc.pixels(), &[[0; 4]; 8]);
        assert!(doc.history.modified());
        assert!(!doc.history.can_undo());
        doc.step(true);
        assert!(!doc.history.modified());
        assert_eq!(doc.pixels()[..4], [red; 4]);
        doc.step(false);
        doc.line((0, 0), (0, 0), 1, [0; 4]);
        doc.history.finish();
        assert!(doc.history.can_redo());
        doc.line((1, 1), (1, 1), 1, red);
        doc.history.finish();
        assert!(!doc.history.can_redo());
        assert!(doc.history.modified());
    }
}

/// Bresenham interpolation keeps even a one-pixel stroke connected.
fn walk_line(from: Point, to: Point, mut visit: impl FnMut(i32, i32)) {
    let (mut x, mut y) = (from.0 as i32, from.1 as i32);
    let (tx, ty) = (to.0 as i32, to.1 as i32);
    let dx = (tx - x).abs();
    let dy = -(ty - y).abs();
    let mut error = dx + dy;
    loop {
        visit(x, y);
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
