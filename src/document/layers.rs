use super::{Document, Pixel, Region};
use crate::history::Change;

#[derive(Clone)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub opacity: u8,
    pub pixels: Vec<Pixel>,
}

impl Layer {
    pub fn new(name: String, pixels: Vec<Pixel>) -> Self {
        Self {
            name,
            visible: true,
            opacity: 100,
            pixels,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Add,
    Duplicate,
    Delete,
    Up,
    Down,
    Merge,
    Flatten,
}

pub fn capacity(width: usize, height: usize) -> usize {
    (256 * 1024 * 1024 / (width * height * 4)).min(128)
}

/// Straight-alpha source over. The checkerboard is only a display aid.
pub(crate) fn over(dst: Pixel, src: Pixel, opacity: u8) -> Pixel {
    let a = (src[3] as u32 * opacity as u32 + 50) / 100;
    if a == 0 {
        return dst;
    }
    if a == 255 {
        return src;
    }
    let b = dst[3] as u32 * (255 - a);
    let sum = a * 255 + b;
    let mut out = [0; 4];
    for i in 0..3 {
        out[i] = ((src[i] as u32 * a * 255 + dst[i] as u32 * b + sum / 2) / sum) as u8;
    }
    out[3] = ((sum + 127) / 255) as u8;
    out
}

fn composite(layers: &[Layer], index: usize) -> Pixel {
    let mut out = [0; 4];
    for layer in layers {
        if layer.visible {
            out = over(out, layer.pixels[index], layer.opacity);
        }
    }
    out
}

impl Document {
    pub fn composite_at(&self, i: usize) -> Pixel {
        composite(&self.layers, i)
    }
    /// Composite a provisional pixel without mutating the active layer.
    pub fn preview_pixel(&self, index: usize, color: Pixel) -> Pixel {
        let mut pixel = composite(&self.layers[..self.active], index);
        pixel = over(pixel, color, self.layers[self.active].opacity);
        for layer in &self.layers[self.active + 1..] {
            if layer.visible {
                pixel = over(pixel, layer.pixels[index], layer.opacity);
            }
        }
        pixel
    }

    pub fn flattened(&self) -> Vec<Pixel> {
        (0..self.width * self.height)
            .map(|i| self.composite_at(i))
            .collect()
    }
    pub fn needs_project(&self) -> bool {
        let layer = &self.layers[0];
        self.layers.len() > 1
            || layer.name != "Background"
            || !layer.visible
            || layer.opacity != 100
    }
    pub fn select(&mut self, i: usize) {
        if self.active != i {
            self.commit_paste();
            self.place_selection();
        }
        self.history.finish();
        self.active = i;
    }
    pub fn allowed(&self, action: Action) -> bool {
        use Action::*;
        let i = self.active;
        let n = self.layers.len();
        match action {
            Add | Duplicate => n < capacity(self.width, self.height),
            Delete => n > 1,
            Up => i + 1 < n,
            Down => i > 0,
            Merge => i > 0 && self.layers[i].visible && self.layers[i - 1].visible,
            Flatten => self.needs_project(),
        }
    }
    pub(super) fn change(&mut self, mut change: Change, next: usize) {
        self.commit_paste();
        self.place_selection();
        self.history.finish();
        change.apply(&mut self.layers, &mut self.width);
        self.height = self.layers[0].pixels.len() / self.width;
        self.history.commit(change, self.active, next);
        self.active = next;
        self.dirty = Some(Region {
            min: [0, 0],
            max: [self.width - 1, self.height - 1],
        });
    }
    pub fn rename(&mut self, name: &str) {
        let name = name.trim();
        if name.chars().count() <= 128 && !name.is_empty() && name != self.layer_name() {
            self.change(Change::Name(self.active, name.into()), self.active);
        }
    }
    pub fn visibility(&mut self, i: usize) {
        self.change(Change::Visibility(i, !self.layers[i].visible), self.active);
    }
    pub fn opacity(&mut self, value: u8, dragging: bool) {
        if dragging && self.history.extending_opacity(self.active) {
            self.layers[self.active].opacity = value;
            self.dirty = Some(Region {
                min: [0, 0],
                max: [self.width - 1, self.height - 1],
            });
            return;
        }
        if value != self.layers[self.active].opacity {
            self.change(Change::Opacity(self.active, value), self.active);
        }
    }
    pub fn action(&mut self, action: Action) {
        self.commit_paste();
        use Action::*;
        if !self.allowed(action) {
            return;
        }
        let i = self.active;
        let n = self.layers.len();
        match action {
            Up => self.change(Change::Swap(i, i + 1), i + 1),
            Down => self.change(Change::Swap(i, i - 1), i - 1),
            Add | Duplicate => {
                let layer = if action == Duplicate {
                    let mut copy = self.layers[i].clone();
                    copy.name = format!("{} copy", copy.name.chars().take(123).collect::<String>());
                    copy
                } else {
                    let mut number = n;
                    while self
                        .layers
                        .iter()
                        .any(|l| l.name == format!("Layer {number}"))
                    {
                        number += 1;
                    }
                    Layer::new(
                        format!("Layer {number}"),
                        vec![[0; 4]; self.width * self.height],
                    )
                };
                self.change(
                    Change::Replace {
                        start: i + 1,
                        count: 0,
                        layers: vec![layer],
                    },
                    i + 1,
                );
            }
            Delete => self.change(
                Change::Replace {
                    start: i,
                    count: 1,
                    layers: vec![],
                },
                i.min(n - 2),
            ),
            Merge | Flatten => {
                let (start, count, name) = if action == Merge {
                    (i - 1, 2, self.layers[i - 1].name.clone())
                } else {
                    (0, n, "Background".into())
                };
                let stack = &self.layers[start..start + count];
                let pixels = (0..self.width * self.height)
                    .map(|j| composite(stack, j))
                    .collect();
                self.change(
                    Change::Replace {
                        start,
                        count,
                        layers: vec![Layer::new(name, pixels)],
                    },
                    start,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, *};
    const RED: Pixel = [255, 0, 0, 255];

    #[test]
    fn preview_respects_upper_layers_and_active_opacity() {
        let mut doc = Document::blank(2, 1);
        doc.action(Add);
        doc.opacity(50, false);
        doc.action(Add);
        doc.line((0, 0), (0, 0), 1, [0, 0, 255, 255]);
        doc.select(1);
        let preview = [doc.preview_pixel(0, RED), doc.preview_pixel(1, RED)];
        assert_eq!(preview, [[0, 0, 255, 255], [255, 0, 0, 128]]);
        doc.line((0, 0), (1, 0), 1, RED);
        assert_eq!(doc.flattened(), preview);
    }

    #[test]
    fn switching_and_reordering_preserves_stroke_targets() {
        let mut doc = Document::from_pixels(2, 2, vec![[255; 4]; 4]);
        doc.action(Add);
        doc.line((0, 0), (0, 0), 1, RED);
        doc.select(0);
        doc.action(Up);
        assert_eq!(doc.sample((0, 0)), [255; 4]);
        doc.step(false);
        assert_eq!(doc.active, 0);
        assert_eq!(doc.sample((0, 0)), RED);
        doc.step(false);
        assert_eq!(doc.active, 1);
        assert_eq!(doc.pixels()[0], [0; 4]);
        doc.step(false);
        assert_eq!(doc.layers.len(), 1);
        assert!(!doc.history.modified());
        for _ in 0..3 {
            doc.step(true);
        }
        assert_eq!(doc.layers[0].pixels[0], RED);
        assert_eq!(doc.layer_name(), "Background");
    }

    #[test]
    fn duplicate_and_delete_are_independent_and_reversible() {
        let mut doc = Document::blank(2, 2);
        assert!(!doc.allowed(Delete));
        doc.action(Duplicate);
        doc.line((0, 0), (0, 0), 1, RED);
        assert_eq!(doc.layers[0].pixels[0], [0; 4]);
        doc.action(Delete);
        assert_eq!(doc.layers.len(), 1);
        doc.step(false);
        assert_eq!(doc.pixels()[0], RED);
        doc.step(true);
        assert_eq!(doc.layers.len(), 1);
    }

    #[test]
    fn merge_flatten_and_opacity_use_straight_alpha() {
        let mut doc = Document::blank(1, 1);
        doc.visibility(0);
        doc.action(Add);
        doc.line((0, 0), (0, 0), 1, RED);
        doc.opacity(25, false);
        doc.opacity(50, true);
        assert_eq!(doc.flattened(), [[255, 0, 0, 128]]);
        doc.step(false);
        assert_eq!(doc.flattened(), [RED]);
        doc.step(true);
        assert!(!doc.allowed(Merge));
        doc.action(Add);
        doc.line((0, 0), (0, 0), 1, [0, 0, 255, 128]);
        let expected = doc.flattened();
        assert_eq!(expected, [[85, 0, 170, 192]]);
        doc.action(Merge);
        assert_eq!(doc.layers.len(), 2);
        assert_eq!(doc.flattened(), expected);
        doc.action(Flatten);
        assert_eq!(doc.layers.len(), 1);
        assert_eq!(doc.pixels(), expected);
        doc.step(false);
        assert!(!doc.layers[0].visible);
        doc.step(false);
        assert_eq!(doc.layers.len(), 3);
        assert_eq!(doc.layers[1].opacity, 50);
    }
}
