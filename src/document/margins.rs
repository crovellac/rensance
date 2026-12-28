use super::{Document, Layer, layers};
use crate::{files, history::Change};

#[derive(Default, Clone, Copy, PartialEq)]
pub struct Margins {
    pub top: u16,
    pub bottom: u16,
    pub left: u16,
    pub right: u16,
}

/// Sides that gain or lose pixels. The opposite corner stays fixed.
#[derive(Default, Clone, Copy)]
pub struct Edges {
    pub left: bool,
    pub top: bool,
}

impl Document {
    fn white_base(&self) -> Option<usize> {
        self.layers
            .iter()
            .position(|l| l.visible && l.opacity == 100)
    }

    pub fn expanded_size(&self, m: Margins, limit: usize) -> files::Result<(usize, usize)> {
        let w = self.width + m.left as usize + m.right as usize;
        let h = self.height + m.top as usize + m.bottom as usize;
        self.check_size(w as u32, h as u32, limit)?;
        if m != Margins::default()
            && self.white_base().is_none()
            && self.layers.len() >= layers::capacity(w, h)
        {
            return Err("White margins would exceed the layer storage limit.".into());
        }
        Ok((w, h))
    }

    pub fn extend_canvas(&mut self, m: Margins, limit: usize) -> files::Result<()> {
        let (w, h) = self.expanded_size(m, limit)?;
        if m != Margins::default() {
            self.commit_paste();
            let layers = self.reframed(w, h, m.left as isize, m.top as isize, true);
            let active = self.active + layers.len() - self.layers.len();
            self.selection = None;
            self.change(Change::Canvas { width: w, layers }, active);
        }
        Ok(())
    }

    pub fn size_canvas(
        &mut self,
        w: usize,
        h: usize,
        edges: Edges,
        limit: usize,
    ) -> files::Result<()> {
        self.check_size(w.try_into()?, h.try_into()?, limit)?;
        if (w, h) != (self.width, self.height) {
            self.commit_paste();
            let dx = if edges.left {
                w as isize - self.width as isize
            } else {
                0
            };
            let dy = if edges.top {
                h as isize - self.height as isize
            } else {
                0
            };
            let layers = self.reframed(w, h, dx, dy, false);
            self.selection = None;
            self.change(Change::Canvas { width: w, layers }, self.active);
        }
        Ok(())
    }

    pub(super) fn reframed(
        &self,
        width: usize,
        height: usize,
        dx: isize,
        dy: isize,
        white: bool,
    ) -> Vec<Layer> {
        let (sx, sy) = ((-dx).max(0) as usize, (-dy).max(0) as usize);
        let (x, y) = (dx.max(0) as usize, dy.max(0) as usize);
        let cols = (self.width - sx).min(width - x);
        let rows = (self.height - sy).min(height - y);
        let base = if white { self.white_base() } else { None };
        let mut layers = Vec::new();
        if white && base.is_none() {
            let mut pixels = vec![[255; 4]; width * height];
            for row in pixels.chunks_exact_mut(width).skip(y).take(rows) {
                row[x..x + cols].fill([0; 4]);
            }
            layers.push(Layer::new("Margins".into(), pixels));
        }
        for (index, layer) in self.layers.iter().enumerate() {
            let fill = if Some(index) == base {
                [255; 4]
            } else {
                [0; 4]
            };
            let mut pixels = vec![fill; width * height];
            for row in 0..rows {
                let from = (row + sy) * self.width + sx;
                let to = (row + y) * width + x;
                pixels[to..to + cols].copy_from_slice(&layer.pixels[from..from + cols]);
            }
            layers.push(Layer {
                name: layer.name.clone(),
                visible: layer.visible,
                opacity: layer.opacity,
                pixels,
            });
        }
        layers
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn margins_preserve_pixels_layers_and_history() {
        let original = vec![[1, 2, 3, 99], [0; 4]];
        let mut doc = Document::from_pixels(2, 1, original.clone());
        doc.layers
            .push(Layer::new("Ink".into(), vec![[0; 4], [2; 4]]));
        doc.active = 1;
        let margins = Margins {
            top: 2,
            bottom: 1,
            left: 1,
            right: 3,
        };
        assert!(doc.extend_canvas(margins, 5).is_err());
        assert!(!doc.history.modified());
        doc.extend_canvas(margins, 8192).unwrap();
        assert_eq!((doc.width, doc.height), (6, 4));
        assert_eq!(&doc.layers[0].pixels[13..15], &original);
        assert_eq!(doc.pixels()[14], [2; 4]);
        assert_eq!(doc.pixels()[0], [0; 4]);
        assert_eq!(doc.sample((5, 3)), [255; 4]);
        doc.step(false);
        assert_eq!(doc.layers[0].pixels, original);
        assert_eq!((doc.width, doc.height, doc.active), (2, 1, 1));
        doc.step(true);
        assert_eq!(doc.pixels()[14], [2; 4]);
    }

    #[test]
    fn translucent_image_gets_white_border_only() {
        let mut doc = Document::from_pixels(1, 1, vec![[42; 4]]);
        doc.layers[0].opacity = 50;
        let before = doc.sample((0, 0));
        doc.extend_canvas(
            Margins {
                top: 1,
                ..Default::default()
            },
            8192,
        )
        .unwrap();
        assert_eq!(doc.active, 1);
        assert_eq!(doc.sample((0, 0)), [255; 4]);
        assert_eq!(doc.sample((0, 1)), before);
        doc.step(false);
        assert_eq!(doc.active, 0);
        assert_eq!(doc.layers.len(), 1);
    }

    #[test]
    fn exact_size_crops_and_extends_in_one_undoable_change() {
        let mut doc = Document::from_pixels(2, 2, vec![[1; 4], [2; 4], [3; 4], [4; 4]]);
        doc.layers.push(Layer::new("Ink".into(), vec![[22; 4]; 4]));
        doc.layers[1].visible = false;
        doc.size_canvas(1, 3, Edges::default(), 8192).unwrap();
        assert_eq!(doc.pixels(), [[1; 4], [3; 4], [0; 4]]);
        assert_eq!(doc.layers[1].pixels, [[22; 4], [22; 4], [0; 4]]);
        assert!(!doc.layers[1].visible);
        doc.step(false);
        assert_eq!(doc.pixels(), [[1; 4], [2; 4], [3; 4], [4; 4]]);
        doc.step(true);
        assert_eq!((doc.width, doc.height), (1, 3));
        assert!(doc.size_canvas(0, 3, Edges::default(), 8192).is_err());
    }

    #[test]
    fn independently_choose_edges_for_crop_and_growth() {
        let original: Vec<_> = (1..=6).map(|v| [v; 4]).collect();
        for top in [true, false] {
            for left in [true, false] {
                let mut doc = Document::from_pixels(3, 2, original.clone());
                let edges = Edges { left, top };
                doc.size_canvas(2, 3, edges, 8192).unwrap();
                let first = if left { 2 } else { 1 };
                let mut expected = vec![[first; 4], [first + 1; 4], [first + 3; 4], [first + 4; 4]];
                expected.splice(if top { 0..0 } else { 4..4 }, [[0; 4]; 2]);
                assert_eq!(doc.pixels(), expected);
                doc.step(false);
                assert_eq!(doc.pixels(), original);
                doc.size_canvas(4, 1, edges, 8192).unwrap();
                let first = if top { 4 } else { 1 };
                let mut expected = vec![[first; 4], [first + 1; 4], [first + 2; 4]];
                expected.insert(if left { 0 } else { 3 }, [0; 4]);
                assert_eq!(doc.pixels(), expected);
            }
        }
    }
}
