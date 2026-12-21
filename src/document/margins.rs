use super::{Document, Layer, layers};
use crate::{files, history::Change};

#[derive(Default, Clone, Copy, PartialEq)]
pub struct Margins {
    pub top: u16,
    pub bottom: u16,
    pub left: u16,
    pub right: u16,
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
        files::validate(w as u32, h as u32, limit)?;
        if self.layers.len() + usize::from(self.white_base().is_none()) > layers::capacity(w, h) {
            return Err("These margins would exceed the layer storage limit.".into());
        }
        Ok((w, h))
    }

    pub fn extend_canvas(&mut self, m: Margins, limit: usize) -> files::Result<()> {
        let (width, height) = self.expanded_size(m, limit)?;
        if m == Margins::default() {
            return Ok(());
        }
        let base = self.white_base();
        let mut layers = Vec::new();
        // Preserve visibility and opacity even when no existing layer can hold opaque white.
        if base.is_none() {
            let mut pixels = vec![[255; 4]; width * height];
            for row in pixels
                .chunks_exact_mut(width)
                .skip(m.top as usize)
                .take(self.height)
            {
                row[m.left as usize..][..self.width].fill([0; 4]);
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
            for (y, row) in layer.pixels.chunks_exact(self.width).enumerate() {
                let start = (y + m.top as usize) * width + m.left as usize;
                pixels[start..start + self.width].copy_from_slice(row);
            }
            layers.push(Layer {
                name: layer.name.clone(),
                visible: layer.visible,
                opacity: layer.opacity,
                pixels,
            });
        }
        self.selection = None;
        self.change(
            Change::Canvas { width, layers },
            self.active + usize::from(base.is_none()),
        );
        Ok(())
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
}
