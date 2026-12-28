//! Whole-image edits keep the layer stack intact.
use super::{Document, Layer, Pixel, layers::capacity};
use crate::{files, history::Change};

#[derive(Clone, Copy, PartialEq)]
pub enum Transform {
    Clockwise,
    Counterclockwise,
    HalfTurn,
    Horizontal,
    Vertical,
    Resize(u32, u32, bool),
}

impl Document {
    pub fn check_size(&self, w: u32, h: u32, limit: usize) -> files::Result<()> {
        files::validate(w, h, limit)?;
        if self.layers.len() > capacity(w as usize, h as usize) {
            return Err("These dimensions exceed the layer storage limit.".into());
        }
        Ok(())
    }

    pub fn transform(&mut self, op: Transform, limit: usize) -> files::Result<()> {
        use Transform::*;
        let (w, h) = (self.width, self.height);
        let (width, height) = match op {
            Clockwise | Counterclockwise => (h, w),
            Resize(a, b, _) => (a as usize, b as usize),
            _ => (w, h),
        };
        self.check_size(width as u32, height as u32, limit)?;
        if matches!(op, Resize(..)) && (width, height) == (w, h) {
            return Ok(());
        }
        self.commit_paste();
        let layers = self
            .layers
            .iter()
            .map(|layer| {
                let src = &layer.pixels;
                let pixels = if matches!(op, Resize(_, _, true)) {
                    smooth(src, w, h, width, height)
                } else {
                    let mut out = Vec::with_capacity(width * height);
                    for y in 0..height {
                        for x in 0..width {
                            let (sx, sy) = match op {
                                Clockwise => (y, h - 1 - x),
                                Counterclockwise => (w - 1 - y, x),
                                HalfTurn => (w - 1 - x, h - 1 - y),
                                Horizontal => (w - 1 - x, y),
                                Vertical => (x, h - 1 - y),
                                Resize(..) => (
                                    (2 * x + 1) * w / (2 * width),
                                    (2 * y + 1) * h / (2 * height),
                                ),
                            };
                            out.push(src[sy * w + sx]);
                        }
                    }
                    out
                };
                Layer {
                    name: layer.name.clone(),
                    opacity: layer.opacity,
                    visible: layer.visible,
                    pixels,
                }
            })
            .collect();
        self.selection = None;
        self.change(Change::Canvas { width, layers }, self.active);
        Ok(())
    }
}

// Bilinear interpolation in premultiplied alpha prevents color bleeding from transparent pixels.
// Sample directly into the result to avoid a large intermediate for wide-to-tall resizes.
fn smooth(src: &[Pixel], w: usize, h: usize, width: usize, height: usize) -> Vec<Pixel> {
    fn axis(i: usize, from: usize, to: usize) -> (usize, usize, f32) {
        let pos = ((i as f32 + 0.5) * from as f32 / to as f32 - 0.5).clamp(0., (from - 1) as f32);
        (pos as usize, (pos as usize + 1).min(from - 1), pos.fract())
    }
    let cols: Vec<_> = (0..width).map(|x| axis(x, w, width)).collect();
    let mut result = Vec::with_capacity(width * height);
    for y in 0..height {
        let (a, b, v) = axis(y, h, height);
        for &(l, r, u) in &cols {
            let mut sums = [0f32; 4];
            for (i, weight) in [
                (a * w + l, (1. - u) * (1. - v)),
                (a * w + r, u * (1. - v)),
                (b * w + l, (1. - u) * v),
                (b * w + r, u * v),
            ] {
                let p = src[i];
                let alpha = p[3] as f32 * weight;
                sums[3] += alpha;
                for c in 0..3 {
                    sums[c] += alpha * p[c] as f32;
                }
            }
            let alpha = sums[3];
            let mut out = [0; 4];
            if alpha > 0. {
                for c in 0..3 {
                    out[c] = (sums[c] / alpha).round() as u8;
                }
                out[3] = alpha.round() as u8;
            }
            result.push(out);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{Transform::*, *};
    #[test]
    fn transforms_are_reversible_across_hidden_layers() {
        for (op, expected) in [
            (Clockwise, [4, 1, 5, 2, 6, 3]),
            (Counterclockwise, [3, 6, 2, 5, 1, 4]),
            (HalfTurn, [6, 5, 4, 3, 2, 1]),
            (Horizontal, [3, 2, 1, 6, 5, 4]),
            (Vertical, [4, 5, 6, 1, 2, 3]),
        ] {
            let pixels: Vec<_> = (1..=6).map(|v| [v; 4]).collect();
            let mut doc = Document::from_pixels(3, 2, pixels.clone());
            doc.layers.push(doc.layers[0].clone());
            doc.layers[1].visible = false;
            doc.active = 1;
            doc.selection = Some(doc.all());
            doc.transform(op, 8192).unwrap();
            assert!(doc.selection.is_none());
            assert_eq!(doc.active, 1);
            assert!(!doc.layers[1].visible);
            for l in &doc.layers {
                assert_eq!(l.pixels, expected.map(|v| [v; 4]));
            }
            doc.step(false);
            assert_eq!((doc.width, doc.height), (3, 2));
            assert_eq!(doc.pixels(), pixels);
            doc.step(true);
            assert_eq!(doc.pixels(), expected.map(|v| [v; 4]));
        }
    }
    #[test]
    fn resize_clips_limits_and_avoids_transparent_halos() {
        let a = [255, 0, 0, 255];
        let b = [0, 0, 255, 0];
        let mut doc = Document::from_pixels(2, 1, vec![a, b]);
        assert!(doc.transform(Resize(20, 1, false), 10).is_err());
        doc.transform(Resize(2, 1, false), 10).unwrap();
        assert!(!doc.history.modified());
        doc.transform(Resize(4, 1, false), 10).unwrap();
        assert_eq!(doc.pixels(), [a, a, b, b]);
        doc.step(false);
        doc.transform(Resize(3, 1, true), 10).unwrap();
        assert_eq!(doc.pixels()[1], [255, 0, 0, 128]);
    }
}

#[cfg(test)]
#[test]
#[ignore = "run explicitly with cargo test --release desktop_timings -- --ignored --nocapture"]
fn desktop_timings() {
    use super::layers::Action;
    use std::time::Instant;
    let mut doc = Document::blank(1920, 1080);
    doc.action(Action::Add);
    let now = Instant::now();
    doc.fill((0, 0), [10, 40, 120, 128], 0);
    doc.history.finish();
    println!("1080p fill and history {:?}", now.elapsed());
    let now = Instant::now();
    let (_, bytes) = doc.take_update().unwrap();
    assert_eq!(bytes.len(), 1920 * 1080 * 4);
    println!("1080p two-layer composite {:?}", now.elapsed());
    let now = Instant::now();
    doc.transform(Transform::Clockwise, 8192).unwrap();
    println!("Two-layer quarter turn {:?}", now.elapsed());
    let now = Instant::now();
    doc.transform(Transform::Resize(540, 960, true), 8192)
        .unwrap();
    println!("Two-layer smooth half size {:?}", now.elapsed());
    assert_eq!(doc.pixels()[0], [10, 40, 120, 128]);
    doc.step(false);
    doc.step(false);
    assert_eq!(doc.width, 1920);
}
