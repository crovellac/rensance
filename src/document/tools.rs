use super::{Document, Pixel, Point, Region};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Line,
    Rectangle,
    Ellipse,
}

#[derive(Clone, Copy)]
pub struct Figure {
    pub kind: Shape,
    pub start: Point,
    pub end: Point,
    pub width: u32,
    pub filled: bool,
    pub color: Pixel,
}

impl Figure {
    /// Snap to a square or to the nearest 45-degree direction, keeping the
    /// anchor fixed even when the constrained endpoint hits the canvas edge.
    pub fn constrain(&mut self, doc: &Document) {
        let (x, y) = self.start;
        let (u, v) = self.end;
        let (dx, dy) = (u.abs_diff(x), v.abs_diff(y));
        if self.kind == Shape::Line {
            if dy as f32 <= dx as f32 * 0.414214 {
                self.end.1 = y;
                return;
            }
            if dx as f32 <= dy as f32 * 0.414214 {
                self.end.0 = x;
                return;
            }
        }
        let w = if u < x { x } else { doc.width as u32 - 1 - x };
        let h = if v < y { y } else { doc.height as u32 - 1 - y };
        let side = dx.max(dy).min(w).min(h);
        self.end = (
            if u < x { x - side } else { x + side },
            if v < y { y - side } else { y + side },
        );
    }

    /// Horizontal runs [left,right) are shared by the preview and commit.
    pub fn spans(&self, dimensions: (usize, usize), mut emit: impl FnMut(u32, u32, u32)) {
        if self.kind == Shape::Line {
            // Merge round stamps into one run per affected row, keeping the
            // preview mesh small even for thick strokes across large photos.
            let (width, height) = dimensions;
            let d = self.width as i32;
            let mut rows = vec![(width as i32, 0); height];
            super::walk_line(self.start, self.end, |x, y| {
                let top = y - d / 2;
                for offset in 0..d {
                    let Some((left, right)) = rows.get_mut((top + offset) as usize) else {
                        continue;
                    };
                    let dy = 2 * offset + 1 - d;
                    let inset = (d - (d * d - dy * dy).isqrt()) / 2;
                    *left = (*left).min((x - d / 2 + inset).max(0));
                    *right = (*right).max((x - d / 2 + d - inset).min(width as i32));
                }
            });
            for (y, (a, b)) in rows.into_iter().enumerate() {
                if a < b {
                    emit(y as u32, a as u32, b as u32)
                }
            }
            return;
        }
        let ((x, y), (u, v)) = (self.start, self.end);
        let (left, top) = (x.min(u), y.min(v));
        let (w, h) = (x.abs_diff(u) + 1, y.abs_diff(v) + 1);
        let inset = self.width;
        for row in 0..h {
            let interval = |pad: u32| {
                let width = w - 2 * pad;
                let height = h - 2 * pad;
                let edge = if self.kind == Shape::Ellipse {
                    let t = (2. * (row - pad) as f64 + 1.) / height as f64 - 1.;
                    let extent = width as f64 * (1. - t * t).sqrt();
                    (((width as f64 - extent) * 0.5).round() as u32).min((width - 1) / 2)
                } else {
                    0
                };
                (left + pad + edge, left + w - pad - edge)
            };
            let (a, b) = interval(0);
            if self.filled || w <= 2 * inset || h <= 2 * inset || row < inset || row >= h - inset {
                emit(top + row, a, b);
            } else {
                let (c, d) = interval(inset);
                emit(top + row, a, c);
                emit(top + row, d, b);
            }
        }
    }
}

impl Document {
    pub(super) fn put(&mut self, x: usize, y: usize, color: Pixel) {
        self.place_selection();
        if !self.selected(x, y) {
            return;
        }
        let index = y * self.width + x;
        let pixel = &mut self.layers[self.active].pixels[index];
        if *pixel != color {
            self.history.record(self.active, index, *pixel);
            *pixel = color;
            Region::include(&mut self.dirty, [x, y], [x, y]);
        }
    }

    pub fn figure(&mut self, figure: Figure) {
        figure.spans((self.width, self.height), |y, a, b| {
            for x in a..b {
                self.put(x as usize, y as usize, figure.color)
            }
        });
    }

    /// Four-connected fill. Compare to the original seed, never a neighbor,
    /// so a gradual gradient cannot leak past the selected tolerance.
    pub fn fill(&mut self, seed: Point, color: Pixel, tolerance: u8) {
        let (x, y) = (seed.0 as usize, seed.1 as usize);
        let target = self.pixels()[y * self.width + x];
        if target == color && tolerance == 0 {
            return;
        }
        let close = |pixel: Pixel| {
            tolerance == 255
                || if tolerance == 0 {
                    pixel == target
                } else {
                    pixel
                        .iter()
                        .zip(target)
                        .all(|(a, b)| a.abs_diff(b) <= tolerance)
                }
        };
        let mut visited = vec![false; self.width * self.height];
        let mut stack = vec![(x, y)];
        while let Some((x, y)) = stack.pop() {
            let matches = |x: usize| {
                let i = y * self.width + x;
                !visited[i] && self.selected(x, y) && close(self.pixels()[i])
            };
            if !matches(x) {
                continue;
            }
            let mut left = x;
            while left > 0 && matches(left - 1) {
                left -= 1;
            }
            let mut right = x + 1;
            while right < self.width && matches(right) {
                right += 1;
            }
            for col in left..right {
                visited[y * self.width + col] = true;
                self.put(col, y, color);
            }
            for row in [y.checked_sub(1), (y + 1 < self.height).then_some(y + 1)]
                .into_iter()
                .flatten()
            {
                let mut run = false;
                for col in left..right {
                    let i = row * self.width + col;
                    let inside = !visited[i] && self.selected(col, row) && close(self.pixels()[i]);
                    if inside && !run {
                        stack.push((col, row));
                    }
                    run = inside;
                }
            }
        }
    }

    pub fn spray(&mut self, center: Point, diameter: u32, density: u32, color: Pixel) {
        let d = diameter as i32;
        for _ in 0..density {
            let (x, y) = loop {
                let (u, v) = (fastrand::i32(0..d), fastrand::i32(0..d));
                if (2 * u + 1 - d).pow(2) + (2 * v + 1 - d).pow(2) <= d * d {
                    break (center.0 as i32 + u - d / 2, center.1 as i32 + v - d / 2);
                }
            };
            if (x as usize) < self.width && (y as usize) < self.height {
                self.put(x as usize, y as usize, color);
            }
        }
    }

    /// Overlapping round dabs with a feathered edge. Blend in straight RGBA
    /// so painting over transparent pixels does not introduce a dark halo.
    pub fn brush(&mut self, from: Point, to: Point, size: u32, color: Pixel) {
        let radius = size as f32 * 0.5;
        let dx = to.0 as f32 - from.0 as f32;
        let dy = to.1 as f32 - from.1 as f32;
        let steps = (dx.hypot(dy) / (radius * 0.35).max(0.5)).ceil() as u32;
        let first = if steps == 0 { 0 } else { 1 };
        for i in first..=steps {
            let t = i as f32 / steps.max(1) as f32;
            let cx = from.0 as f32 + t * dx;
            let cy = from.1 as f32 + t * dy;
            for y in (cy - radius) as usize..=((cy + radius + 0.5) as usize).min(self.height - 1) {
                for x in (cx - radius) as usize..=((cx + radius + 0.5) as usize).min(self.width - 1)
                {
                    let distance = (x as f32 - cx).hypot(y as f32 - cy);
                    let a = ((radius + 0.5 - distance) / (radius * 0.5).max(1.)).clamp(0., 1.);
                    if a == 0. {
                        continue;
                    }
                    let old = self.pixels()[y * self.width + x];
                    let b = (1. - a) * old[3] as f32 / 255.;
                    let mut out = [0; 4];
                    for channel in 0..3 {
                        out[channel] = ((color[channel] as f32 * a + old[channel] as f32 * b)
                            / (a + b))
                            .round() as u8;
                    }
                    out[3] = ((a + b) * 255.).round() as u8;
                    self.put(x, y, out);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RED: Pixel = [255, 0, 0, 255];
    const BLUE: Pixel = [0, 0, 255, 255];

    fn figure(kind: Shape) -> Figure {
        Figure {
            kind,
            start: (8, 8),
            end: (2, 2),
            width: 1,
            filled: false,
            color: RED,
        }
    }

    #[test]
    fn line_matches_pencil_for_even_and_odd_sizes() {
        for width in 1..=16 {
            for end in [(0, 0), (0, 6), (4, 9), (8, 8), (9, 0)] {
                let mut doc = Document::blank(10, 10);
                let mut pencil = Document::blank(10, 10);
                let line = Figure {
                    width,
                    end,
                    ..figure(Shape::Line)
                };
                doc.figure(line);
                pencil.line(line.start, end, width, RED);
                assert_eq!(doc.pixels(), pencil.pixels());
            }
        }
    }

    #[test]
    fn outlines_enclose_fill_and_undo_separately() {
        for kind in [Shape::Rectangle, Shape::Ellipse] {
            let mut doc = Document::blank(11, 11);
            doc.figure(figure(kind));
            doc.history.finish();
            assert_eq!(doc.sample((5, 2)), RED);
            assert_eq!(doc.sample((5, 5)), [255; 4]);
            doc.fill((5, 5), BLUE, 0);
            doc.history.finish();
            assert_eq!(doc.sample((5, 5)), BLUE);
            assert_eq!(doc.sample((0, 0)), [255; 4]);
            doc.step(false);
            assert_eq!(doc.sample((5, 5)), [255; 4]);
            assert_eq!(doc.sample((5, 2)), RED);
            doc.step(false);
            assert!(doc.pixels().iter().all(|&p| p == [255; 4]));
            doc.figure(Figure {
                filled: true,
                ..figure(kind)
            });
            assert_eq!(doc.sample((5, 5)), RED);
            assert_eq!(
                doc.sample((2, 2)),
                if kind == Shape::Ellipse {
                    [255; 4]
                } else {
                    RED
                }
            );
        }
    }

    #[test]
    fn shift_snaps_and_clips_in_all_quadrants() {
        let doc = Document::blank(10, 10);
        for (end, expected) in [
            ((7, 0), (0, 0)),
            ((9, 3), (9, 7)),
            ((3, 9), (7, 9)),
            ((9, 9), (9, 9)),
        ] {
            let mut f = Figure {
                end,
                ..figure(Shape::Ellipse)
            };
            f.constrain(&doc);
            assert_eq!(f.end, expected);
        }
        let mut line = Figure {
            end: (1, 7),
            ..figure(Shape::Line)
        };
        line.constrain(&doc);
        assert_eq!(line.end, (1, 8));
    }

    #[test]
    fn tolerance_is_seed_relative_and_can_include_replacement() {
        let mut doc =
            Document::from_pixels(5, 1, [10, 13, 16, 19, 10].map(|r| [r, 0, 0, 255]).to_vec());
        doc.fill((0, 0), [10, 0, 0, 255], 6);
        assert_eq!(
            doc.pixels().iter().map(|p| p[0]).collect::<Vec<_>>(),
            [10, 10, 10, 19, 10]
        );
        doc.step(false);
        assert_eq!(doc.sample((2, 0)), [16, 0, 0, 255]);
    }

    #[test]
    fn soft_brush_blends_transparency_and_spray_stays_in_radius() {
        let mut doc = Document::from_pixels(21, 21, vec![[0; 4]; 441]);
        doc.brush((10, 10), (10, 10), 10, RED);
        assert_eq!(doc.pixels()[220], RED);
        let edge = doc.pixels()[225];
        assert_eq!(edge[0], 255);
        assert!((1..255).contains(&edge[3]));
        doc.history.finish();
        doc.spray((10, 10), 9, 100, BLUE);
        let mut count = 0;
        for (i, &pixel) in doc.pixels().iter().enumerate() {
            if pixel == BLUE {
                count += 1;
                assert!((i % 21).abs_diff(10).pow(2) + (i / 21).abs_diff(10).pow(2) <= 20);
            }
        }
        assert!(count > 0);
        doc.step(false);
        assert!(!doc.pixels().contains(&BLUE));
    }
}
