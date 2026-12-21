//! Selections are session state. Each row contains disjoint half-open runs
//! relative to the tight bounding box, so moving the mask is inexpensive.
use super::{
    Document, Layer, Pixel, Point, Region, layers,
    tools::{Figure, Shape},
};
use crate::history::Change;
use std::{ops::Range, sync::Arc};

#[derive(Clone, Debug)]
pub struct Selection {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    rows: Arc<Vec<Vec<Range<usize>>>>,
}

pub struct Patch {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Pixel>,
}

impl Selection {
    pub fn shape(start: Point, end: Point, oval: bool) -> Self {
        let x = start.0.min(end.0) as usize;
        let y = start.1.min(end.1) as usize;
        let width = start.0.abs_diff(end.0) as usize + 1;
        let height = start.1.abs_diff(end.1) as usize + 1;
        let kind = if oval {
            Shape::Ellipse
        } else {
            Shape::Rectangle
        };
        let shape = Figure {
            start,
            end,
            kind,
            width: 1,
            filled: true,
            color: [0; 4],
        };
        let mut rows = Vec::with_capacity(height);
        shape.spans((x + width, y + height), |_, a, b| {
            rows.push(std::iter::once(a as usize - x..b as usize - x).collect())
        });
        Self {
            x,
            y,
            width,
            height,
            rows: Arc::new(rows),
        }
    }

    pub fn contains(&self, x: usize, y: usize) -> bool {
        if x < self.x || y < self.y || x >= self.x + self.width || y >= self.y + self.height {
            return false;
        }
        self.rows[y - self.y]
            .iter()
            .any(|r| r.contains(&(x - self.x)))
    }

    pub fn runs(&self) -> impl Iterator<Item = (usize, Range<usize>)> + '_ {
        self.rows.iter().enumerate().flat_map(move |(y, row)| {
            row.iter()
                .map(move |r| (self.y + y, self.x + r.start..self.x + r.end))
        })
    }

    pub fn invert(&self, w: usize, h: usize) -> Option<Self> {
        let mut rows = vec![Vec::new(); h];
        let (mut left, mut right) = (w, 0);
        for (y, row) in rows.iter_mut().enumerate() {
            let mut cursor = 0;
            if y >= self.y && y < self.y + self.height {
                for r in &self.rows[y - self.y] {
                    if cursor < self.x + r.start {
                        row.push(cursor..self.x + r.start);
                    }
                    cursor = self.x + r.end;
                }
            }
            if cursor < w {
                row.push(cursor..w);
            }
            if let (Some(a), Some(b)) = (row.first(), row.last()) {
                left = left.min(a.start);
                right = right.max(b.end);
            }
        }
        let y = rows.iter().position(|r| !r.is_empty())?;
        let height = rows.iter().rposition(|r| !r.is_empty())? + 1 - y;
        let mut rows: Vec<_> = rows.drain(y..y + height).collect();
        for run in rows.iter_mut().flatten() {
            run.start -= left;
            run.end -= left;
        }
        Some(Self {
            x: left,
            y,
            width: right - left,
            height,
            rows: Arc::new(rows),
        })
    }

    pub fn shifted(&self, dx: i32, dy: i32, doc: &Document) -> Self {
        let mut moved = self.clone();
        moved.x = (self.x as i32 + dx).clamp(0, (doc.width - self.width) as i32) as usize;
        moved.y = (self.y as i32 + dy).clamp(0, (doc.height - self.height) as i32) as usize;
        moved
    }

    pub fn bounds(&self) -> Region {
        Region {
            min: [self.x, self.y],
            max: [self.x + self.width - 1, self.y + self.height - 1],
        }
    }

    // Trace only exposed run edges, including the holes of an inverted mask.
    pub fn edges(&self, mut line: impl FnMut(usize, usize, usize, usize)) {
        for (y, row) in self.rows.iter().enumerate() {
            for r in row {
                for x in [r.start, r.end] {
                    line(x, y, x, y + 1);
                }
                for (edge, other) in [(y, y.checked_sub(1)), (y + 1, Some(y + 1))] {
                    let mut start = r.start;
                    if let Some(adjacent) = other.and_then(|i| self.rows.get(i)) {
                        for n in adjacent {
                            if n.end <= start {
                                continue;
                            }
                            if n.start >= r.end {
                                break;
                            }
                            if start < n.start {
                                line(start, edge, n.start, edge);
                            }
                            start = start.max(n.end);
                        }
                    }
                    if start < r.end {
                        line(start, edge, r.end, edge);
                    }
                }
            }
        }
    }
}

impl Document {
    pub fn selected(&self, x: usize, y: usize) -> bool {
        self.selection.as_ref().is_none_or(|s| s.contains(x, y))
    }

    pub fn all(&self) -> Selection {
        Selection::shape(
            (0, 0),
            ((self.width - 1) as u32, (self.height - 1) as u32),
            false,
        )
    }

    pub fn copy_selection(&self) -> Patch {
        let mask = self.selection.clone().unwrap_or_else(|| self.all());
        let mut pixels = vec![[0; 4]; mask.width * mask.height];
        for (y, r) in mask.runs() {
            let src = y * self.width + r.start;
            let dst = (y - mask.y) * mask.width + r.start - mask.x;
            pixels[dst..dst + r.len()].copy_from_slice(&self.pixels()[src..src + r.len()]);
        }
        Patch {
            width: mask.width,
            height: mask.height,
            pixels,
        }
    }

    pub fn clear_selection(&mut self) {
        if let Some(mask) = self.selection.clone() {
            for (y, r) in mask.runs() {
                for x in r {
                    self.put(x, y, [0; 4]);
                }
            }
            self.history.finish();
        }
    }

    pub fn move_selection(&mut self, dest: Selection) {
        let Some(source) = self.selection.take() else {
            return;
        };
        // Read from a snapshot before clearing overlapping source pixels.
        let patch = source
            .runs()
            .flat_map(|(y, r)| {
                self.pixels()[y * self.width + r.start..y * self.width + r.end]
                    .iter()
                    .copied()
            })
            .collect::<Vec<_>>();
        for (y, r) in source.runs() {
            for x in r {
                self.put(x, y, [0; 4]);
            }
        }
        let mut pixels = patch.into_iter();
        for (y, r) in dest.runs() {
            for x in r {
                let color = layers::over(
                    self.pixels()[y * self.width + x],
                    pixels.next().unwrap(),
                    100,
                );
                self.put(x, y, color);
            }
        }
        self.selection = Some(dest);
        self.history.finish();
    }

    pub fn crop(&mut self) {
        let Some(s) = self.selection.take() else {
            return;
        };
        if (s.width, s.height) == (self.width, self.height) {
            return;
        }
        let layers = self
            .layers
            .iter()
            .map(|layer| {
                let mut pixels = Vec::with_capacity(s.width * s.height);
                for y in s.y..s.y + s.height {
                    let i = y * self.width + s.x;
                    pixels.extend_from_slice(&layer.pixels[i..i + s.width]);
                }
                Layer {
                    name: layer.name.clone(),
                    visible: layer.visible,
                    opacity: layer.opacity,
                    pixels,
                }
            })
            .collect();
        self.change(
            Change::Canvas {
                layers,
                width: s.width,
            },
            self.active,
        );
    }

    pub fn paste(&mut self, patch: Patch, texture_limit: usize) -> crate::files::Result<()> {
        let w = self.width.max(patch.width);
        let h = self.height.max(patch.height);
        crate::files::validate(w as u32, h as u32, texture_limit)?;
        if self.layers.len() >= layers::capacity(w, h) {
            return Err("Pasting would exceed the layer storage limit.".into());
        }
        let (x, y) = self
            .selection
            .as_ref()
            .map_or(((w - patch.width) / 2, (h - patch.height) / 2), |s| {
                (s.x.min(w - patch.width), s.y.min(h - patch.height))
            });
        let mut pasted = Layer::new("Pasted".into(), vec![[0; 4]; w * h]);
        for (j, row) in patch.pixels.chunks_exact(patch.width).enumerate() {
            let i = (y + j) * w + x;
            pasted.pixels[i..i + patch.width].copy_from_slice(row);
        }
        let index = self.active + 1;
        if (w, h) == (self.width, self.height) {
            self.change(
                Change::Replace {
                    start: index,
                    count: 0,
                    layers: vec![pasted],
                },
                index,
            );
        } else {
            let mut layers: Vec<_> = self
                .layers
                .iter()
                .map(|layer| {
                    let mut pixels = vec![[0; 4]; w * h];
                    for (j, row) in layer.pixels.chunks_exact(self.width).enumerate() {
                        pixels[j * w..j * w + self.width].copy_from_slice(row);
                    }
                    Layer {
                        name: layer.name.clone(),
                        visible: layer.visible,
                        opacity: layer.opacity,
                        pixels,
                    }
                })
                .collect();
            layers.insert(index, pasted);
            self.change(Change::Canvas { width: w, layers }, index);
        }
        self.selection = Some(Selection::shape(
            (x as u32, y as u32),
            ((x + patch.width - 1) as u32, (y + patch.height - 1) as u32),
            false,
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::layers::Action;
    const RED: Pixel = [255, 0, 0, 255];
    const BLUE: Pixel = [0, 0, 255, 255];

    #[test]
    fn elliptical_copy_and_delete_leave_corners_intact() {
        let mut doc = Document::from_pixels(9, 9, vec![RED; 81]);
        doc.selection = Some(Selection::shape((7, 7), (1, 1), true));
        let patch = doc.copy_selection();
        assert_eq!((patch.width, patch.height), (7, 7));
        assert_eq!(patch.pixels[0], [0; 4]);
        assert_eq!(patch.pixels[24], RED);
        doc.clear_selection();
        assert_eq!(doc.sample((1, 1)), RED);
        assert_eq!(doc.sample((4, 4)), [0; 4]);
        doc.step(false);
        assert_eq!(doc.pixels(), [RED; 81]);
    }

    #[test]
    fn invert_and_draw_respect_mask_including_fill_connectivity() {
        let mut doc = Document::blank(5, 3);
        let middle = Selection::shape((2, 0), (2, 2), false);
        let outside = middle.invert(5, 3).unwrap();
        let back = outside.invert(5, 3).unwrap();
        assert_eq!((back.x, back.width), (2, 1));
        assert!(doc.all().invert(5, 3).is_none());
        doc.selection = Some(outside);
        doc.fill((0, 0), RED, 0);
        assert_eq!(doc.sample((1, 1)), RED);
        assert_eq!(doc.sample((3, 1)), [255; 4]);
        doc.line((0, 1), (4, 1), 1, BLUE);
        assert_eq!(doc.sample((2, 1)), [255; 4]);
        assert_eq!(doc.sample((3, 1)), BLUE);
        doc.brush((2, 1), (2, 1), 6, RED);
        assert_eq!(doc.sample((2, 1)), [255; 4]);
    }

    #[test]
    fn overlapping_move_is_one_edit_and_clamps_to_canvas() {
        let original = vec![RED, BLUE, [0; 4], [255; 4]];
        let mut doc = Document::from_pixels(4, 1, original.clone());
        let mask = Selection::shape((0, 0), (2, 0), false);
        let dest = mask.shifted(20, -5, &doc);
        doc.selection = Some(mask);
        doc.move_selection(dest);
        assert_eq!(doc.pixels(), [[0; 4], RED, BLUE, [255; 4]]);
        doc.step(false);
        assert_eq!(doc.pixels(), original);
        assert!(!doc.history.modified());
        doc.step(true);
        assert_eq!(doc.sample((1, 0)), RED);
    }

    #[test]
    fn crop_resizes_hidden_layers_and_undo_restores_dimensions() {
        let mut doc = Document::blank(6, 5);
        doc.line((2, 2), (2, 2), 1, RED);
        doc.action(Action::Add);
        doc.line((3, 3), (3, 3), 1, BLUE);
        doc.visibility(1);
        doc.selection = Some(Selection::shape((2, 2), (4, 3), false));
        doc.crop();
        assert_eq!((doc.width, doc.height), (3, 2));
        assert_eq!(doc.sample((0, 0)), RED);
        assert_eq!(doc.layers[1].pixels[4], BLUE);
        assert!(!doc.layers[1].visible);
        doc.step(false);
        assert_eq!((doc.width, doc.height), (6, 5));
        assert_eq!(doc.sample((2, 2)), RED);
        doc.step(true);
        assert_eq!(doc.take_update().unwrap().0.size(), [3, 2]);
    }

    #[test]
    fn paste_expands_without_scaling_and_reverts_in_one_step() {
        let mut doc = Document::blank(2, 2);
        doc.paste(
            Patch {
                width: 4,
                height: 1,
                pixels: vec![BLUE; 4],
            },
            8192,
        )
        .unwrap();
        assert_eq!((doc.width, doc.height), (4, 2));
        assert_eq!(doc.active, 1);
        assert_eq!(doc.sample((3, 0)), BLUE);
        assert_eq!(doc.sample((3, 1)), [0; 4]);
        assert_eq!(doc.sample((0, 1)), [255; 4]);
        doc.step(false);
        assert_eq!((doc.width, doc.height, doc.layers.len()), (2, 2, 1));
        doc.step(true);
        assert_eq!(doc.sample((3, 0)), BLUE);
    }
}
