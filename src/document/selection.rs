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
    lifted: Option<Arc<Lifted>>,
}

// Keep the original cutout separate from the pixels under its latest placement.
#[derive(Debug)]
struct Lifted {
    ink: Arc<Vec<Pixel>>,
    under: Vec<Pixel>,
}

pub(super) struct Floating {
    patch: Patch,
    // Only oversized pastes need a provisional canvas enlargement.
    previous: Option<Change>,
}

#[derive(Clone)]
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
            lifted: None,
        }
    }

    pub fn lasso(points: &[Point]) -> Option<Self> {
        let x = points.iter().map(|p| p.0).min()? as usize;
        let y = points.iter().map(|p| p.1).min()? as usize;
        let width = points.iter().map(|p| p.0).max()? as usize + 1 - x;
        let height = points.iter().map(|p| p.1).max()? as usize + 1 - y;
        let mut crossings = vec![Vec::new(); height];
        let mut rows = vec![Vec::new(); height];
        // Include boundary pixels and close the last segment back to the first.
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            super::walk_line(a, b, |col, row| {
                let col = col as usize - x;
                rows[row as usize - y].push(col..col + 1);
            });
            let (lo, hi) = if a.1 < b.1 { (a, b) } else { (b, a) };
            for row in lo.1..hi.1 {
                let t = (row - lo.1) as f64 / (hi.1 - lo.1) as f64;
                let col = lo.0 as f64 + t * (hi.0 as f64 - lo.0 as f64);
                crossings[row as usize - y].push(col.round() as usize - x);
            }
        }
        for (row, mut cuts) in rows.iter_mut().zip(crossings) {
            cuts.sort_unstable();
            for pair in cuts.as_chunks::<2>().0 {
                row.push(pair[0]..pair[1] + 1);
            }
            row.sort_unstable_by_key(|r| r.start);
            let mut merged: Vec<Range<usize>> = Vec::new();
            for run in row.drain(..) {
                if let Some(prev) = merged.last_mut()
                    && run.start <= prev.end
                {
                    prev.end = prev.end.max(run.end);
                } else {
                    merged.push(run);
                }
            }
            *row = merged;
        }
        Some(Self {
            x,
            y,
            width,
            height,
            rows: Arc::new(rows),
            lifted: None,
        })
    }

    fn index(&self, x: usize, y: usize) -> usize {
        (y - self.y) * self.width + x - self.x
    }

    pub fn ink(&self, doc: &Document, x: usize, y: usize) -> Pixel {
        match &self.lifted {
            Some(lift) => lift.ink[self.index(x, y)],
            None => doc.pixels()[y * doc.width + x],
        }
    }

    pub fn under(&self, x: usize, y: usize) -> Pixel {
        self.lifted
            .as_ref()
            .map_or([0; 4], |lift| lift.under[self.index(x, y)])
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
            lifted: None,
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
    pub fn place_selection(&mut self) {
        if let Some(mask) = &mut self.selection {
            mask.lifted = None;
        }
    }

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
        if let Some(floating) = &self.floating {
            return floating.patch.clone();
        }
        let mask = self.selection.clone().unwrap_or_else(|| self.all());
        if let Some(lift) = mask.lifted {
            return Patch {
                width: mask.width,
                height: mask.height,
                pixels: (*lift.ink).clone(),
            };
        }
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
        if self.cancel_paste() {
            return;
        }
        if let Some(mut mask) = self.selection.take() {
            self.uncover(&mask);
            mask.lifted = None;
            self.selection = Some(mask);
            self.history.finish();
        }
    }

    fn uncover(&mut self, mask: &Selection) {
        for (y, r) in mask.runs() {
            for x in r {
                self.put(x, y, mask.under(x, y));
            }
        }
    }

    pub fn move_selection(&mut self, mut dest: Selection) {
        let Some(mask) = self.selection.as_ref() else {
            return;
        };
        if self.floating.is_some() {
            self.invalidate(&mask.bounds());
            self.invalidate(&dest.bounds());
            self.selection = Some(dest);
            return;
        }
        let ink = match &mask.lifted {
            Some(lift) => lift.ink.clone(),
            None => Arc::new(self.copy_selection().pixels),
        };
        // Restore first, so overlapping moves also capture the correct background.
        let source = self.selection.take().unwrap();
        self.uncover(&source);
        let mut under = vec![[0; 4]; dest.width * dest.height];
        for (y, r) in dest.runs() {
            for x in r {
                let i = dest.index(x, y);
                under[i] = self.pixels()[y * self.width + x];
                self.put(x, y, layers::over(under[i], ink[i], 100));
            }
        }
        dest.lifted = Some(Arc::new(Lifted { ink, under }));
        self.selection = Some(dest);
        self.history.finish();
    }

    pub fn commit_paste_keep_selection(&mut self) {
        if self.has_paste() {
            let mask = self.selection.clone();
            self.commit_paste();
            self.selection = mask;
        }
    }

    pub fn crop(&mut self) {
        self.commit_paste_keep_selection();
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

    pub fn has_paste(&self) -> bool {
        self.floating.is_some()
    }

    /// Recovery follows the committed history revision, excluding a pending paste.
    pub fn recovery_snapshot(&self) -> Self {
        let (width, layers) = match self.floating.as_ref().and_then(|f| f.previous.as_ref()) {
            Some(Change::Canvas { width, layers }) => (*width, layers),
            _ => (self.width, &self.layers),
        };
        Self::from_layers(
            width,
            layers[0].pixels.len() / width,
            layers.clone(),
            self.active,
        )
    }

    pub fn modified(&self) -> bool {
        self.has_paste() || self.history.modified()
    }

    pub fn cancel_paste(&mut self) -> bool {
        let Some(floating) = self.floating.take() else {
            return false;
        };
        let mask = self.selection.take().unwrap();
        if let Some(mut old) = floating.previous {
            old.apply(&mut self.layers, &mut self.width);
            self.height = self.pixels().len() / self.width;
            self.dirty = Some(self.all().bounds());
        } else {
            self.invalidate(&mask.bounds());
        }
        true
    }

    pub fn commit_paste(&mut self) {
        let Some(floating) = self.floating.take() else {
            return;
        };
        let mask = self.selection.take().unwrap();
        let active = self.active;
        for (y, r) in mask.runs() {
            for x in r {
                let i = y * self.width + x;
                let ink = floating.patch.pixels[mask.index(x, y)];
                let color = layers::over(self.pixels()[i], ink, 100);
                if floating.previous.is_some() {
                    self.layers[active].pixels[i] = color;
                } else {
                    self.put(x, y, color);
                }
            }
        }
        if let Some(old) = floating.previous {
            self.history.commit(old, active, active);
        } else {
            self.history.finish();
        }
        self.invalidate(&mask.bounds());
    }

    pub fn preview_paste(&self, mask: &Selection, region: &Region, bytes: &mut [u8]) {
        let Some(floating) = &self.floating else {
            return;
        };
        let stride = region.size()[0];
        for (y, r) in mask.runs() {
            if y < region.min[1] || y > region.max[1] {
                continue;
            }
            for x in r.start.max(region.min[0])..r.end.min(region.max[0] + 1) {
                let i = y * self.width + x;
                let ink = floating.patch.pixels[mask.index(x, y)];
                let color = layers::over(self.pixels()[i], ink, 100);
                let offset = ((y - region.min[1]) * stride + x - region.min[0]) * 4;
                bytes[offset..offset + 4].copy_from_slice(&self.preview_pixel(i, color));
            }
        }
    }

    /// A layer name requests insertion above the active layer. Otherwise float on it.
    pub fn paste(
        &mut self,
        patch: Patch,
        layer_name: Option<String>,
        texture_limit: usize,
    ) -> crate::files::Result<()> {
        let w = self.width.max(patch.width);
        let h = self.height.max(patch.height);
        self.check_size(w as u32, h as u32, texture_limit)?;
        if layer_name.is_some() && self.layers.len() >= layers::capacity(w, h) {
            return Err("Pasting would exceed the layer storage limit.".into());
        }
        let layer = &self.layers[self.active];
        if layer_name.is_none() && (!layer.visible || layer.opacity == 0) {
            return Err("Choose a visible layer or use Paste as Layer.".into());
        }
        let (x, y) = self
            .selection
            .as_ref()
            .map_or(((w - patch.width) / 2, (h - patch.height) / 2), |s| {
                (s.x.min(w - patch.width), s.y.min(h - patch.height))
            });
        self.commit_paste();
        self.history.finish();
        let mask = Selection::shape(
            (x as u32, y as u32),
            ((x + patch.width - 1) as u32, (y + patch.height - 1) as u32),
            false,
        );
        let expanded =
            ((w, h) != (self.width, self.height)).then(|| self.reframed(w, h, 0, 0, false));
        if let Some(name) = layer_name {
            let mut pasted = Layer::new(name, vec![[0; 4]; w * h]);
            for (j, row) in patch.pixels.chunks_exact(patch.width).enumerate() {
                let i = (y + j) * w + x;
                pasted.pixels[i..i + patch.width].copy_from_slice(row);
            }
            let index = self.active + 1;
            let change = if let Some(mut layers) = expanded {
                layers.insert(index, pasted);
                Change::Canvas { width: w, layers }
            } else {
                Change::Replace {
                    start: index,
                    count: 0,
                    layers: vec![pasted],
                }
            };
            self.change(change, index);
        } else {
            let previous = expanded.map(|layers| {
                let mut change = Change::Canvas { width: w, layers };
                change.apply(&mut self.layers, &mut self.width);
                self.height = h;
                self.dirty = Some(self.all().bounds());
                change
            });
            self.invalidate(&mask.bounds());
            self.floating = Some(Floating { patch, previous });
        }
        self.selection = Some(mask);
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
        assert_eq!(doc.sample((3, 1)), [0; 4]);
        doc.line((0, 1), (4, 1), 1, BLUE);
        assert_eq!(doc.sample((2, 1)), [0; 4]);
        assert_eq!(doc.sample((3, 1)), BLUE);
        doc.brush((2, 1), (2, 1), 6, RED);
        assert_eq!(doc.sample((2, 1)), [0; 4]);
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
            Some("Pasted".into()),
            8192,
        )
        .unwrap();
        assert_eq!((doc.width, doc.height), (4, 2));
        assert_eq!(doc.active, 1);
        assert_eq!(doc.sample((3, 0)), BLUE);
        assert_eq!(doc.sample((3, 1)), [0; 4]);
        assert_eq!(doc.sample((0, 1)), [0; 4]);
        doc.step(false);
        assert_eq!((doc.width, doc.height, doc.layers.len()), (2, 2, 1));
        doc.step(true);
        assert_eq!(doc.sample((3, 0)), BLUE);
    }

    #[test]
    fn repeated_overlap_preserves_cutout_and_restores_each_background() {
        let half = [255, 0, 0, 128];
        let blank = [0; 4];
        let original = vec![RED, blank, half, BLUE, BLUE, BLUE, RED, RED, BLUE];
        let mut doc = Document::from_pixels(9, 1, original.clone());
        doc.selection = Some(Selection::shape((0, 0), (2, 0), false));
        let shift = |d: &mut Document, n| {
            let next = d.selection.as_ref().unwrap().shifted(n, 0, d);
            d.move_selection(next);
        };
        shift(&mut doc, 3);
        let first = doc.pixels().to_vec();
        assert_eq!(doc.copy_selection().pixels, original[..3]);
        shift(&mut doc, 1);
        assert_eq!(doc.pixels()[3], BLUE);
        assert_eq!(doc.pixels()[5], BLUE);
        assert_eq!(doc.pixels()[6], RED);
        shift(&mut doc, 2);
        assert_eq!(doc.copy_selection().pixels, original[..3]);
        assert_eq!(doc.pixels()[3..6], [BLUE; 3]);
        doc.clear_selection();
        assert_eq!(&doc.pixels()[3..], &original[3..]);
        for _ in 0..3 {
            doc.step(false);
        }
        assert_eq!(doc.pixels(), first);
        doc.step(false);
        assert_eq!(doc.pixels(), original);
    }

    #[test]
    fn lasso_closes_concave_path_and_moves_only_the_interior() {
        let mask = Selection::lasso(&[
            (1, 1),
            (7, 1),
            (7, 7),
            (5, 7),
            (5, 3),
            (3, 3),
            (3, 7),
            (1, 7),
        ])
        .unwrap();
        assert!(mask.contains(1, 5) && mask.contains(4, 2));
        assert!(!mask.contains(4, 5));
        assert_eq!(mask.runs().filter(|(y, _)| *y == 5).count(), 2);
        let mut doc = Document::from_pixels(16, 8, vec![RED; 128]);
        let dest = mask.shifted(8, 0, &doc);
        doc.selection = Some(mask);
        doc.move_selection(dest);
        assert_eq!(doc.sample((4, 5)), RED);
        assert_eq!(doc.sample((2, 5)), [0; 4]);
        assert_eq!(doc.copy_selection().pixels[4 * 7 + 3], [0; 4]);
    }

    #[test]
    fn paste_floats_over_active_layer_and_undo_restores_background() {
        let mut doc = Document::from_pixels(6, 1, vec![BLUE; 6]);
        doc.layers
            .push(Layer::new("Overlay".into(), vec![[0, 255, 0, 55]; 6]));
        doc.layers[0].opacity = 65;
        let before = doc.flattened();
        let patch = Patch {
            width: 2,
            height: 1,
            pixels: vec![[0; 4], [255, 0, 0, 128]],
        };
        doc.paste(patch.clone(), None, 8192).unwrap();
        assert_eq!(doc.layers.len(), 2);
        assert_eq!(doc.active, 0);
        assert!(doc.modified());
        for n in [-2, 4] {
            let dest = doc.selection.as_ref().unwrap().shifted(n, 0, &doc);
            doc.move_selection(dest);
        }
        assert_eq!(doc.copy_selection().pixels, patch.pixels);
        assert_eq!(doc.flattened(), before);
        assert!(!doc.history.can_undo());
        let (region, mut bytes) = doc.take_update().unwrap();
        doc.preview_paste(doc.selection.as_ref().unwrap(), &region, &mut bytes);
        doc.commit_paste();
        assert_eq!(bytes, doc.flattened().as_flattened());
        assert_eq!(doc.pixels()[..5], [BLUE; 5]);
        assert_eq!(doc.pixels()[5], [128, 0, 127, 255]);
        doc.step(false);
        assert_eq!(doc.flattened(), before);
        assert!(!doc.modified());
        doc.step(true);
        assert_eq!(doc.pixels()[5], [128, 0, 127, 255]);
    }

    #[test]
    fn oversized_paste_can_cancel_or_commit_in_one_edit() {
        let mut doc = Document::from_pixels(2, 2, vec![BLUE; 4]);
        let patch = Patch {
            width: 4,
            height: 1,
            pixels: vec![RED; 4],
        };
        doc.paste(patch.clone(), None, 8192).unwrap();
        assert_eq!(doc.width, 4);
        let snapshot = doc.recovery_snapshot();
        assert_eq!((snapshot.width, snapshot.height), (2, 2));
        assert_eq!(snapshot.pixels(), [BLUE; 4]);
        doc.clear_selection();
        assert_eq!(doc.width, 2);
        assert!(!doc.modified());
        doc.paste(patch, None, 8192).unwrap();
        doc.commit_paste();
        assert_eq!(doc.pixels()[..4], [RED; 4]);
        doc.step(false);
        assert_eq!(doc.pixels(), [BLUE; 4]);
        doc.step(true);
        assert_eq!(doc.pixels()[..4], [RED; 4]);
    }
}
