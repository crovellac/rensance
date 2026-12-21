//! Reversible edits swap their payload with the document on undo and redo.
use crate::document::{Layer, Pixel, Region};
use std::collections::VecDeque;

pub enum Change {
    Pixels(Vec<(u32, Pixel)>),
    Canvas {
        layers: Vec<Layer>,
        width: usize,
    },
    Name(usize, String),
    Visibility(usize, bool),
    Opacity(usize, u8),
    Swap(usize, usize),
    /// Replace a contiguous range, retaining only the removed layers.
    Replace {
        start: usize,
        count: usize,
        layers: Vec<Layer>,
    },
}

impl Change {
    fn bytes(&self) -> usize {
        match self {
            Self::Pixels(data) => data.capacity() * size_of::<(u32, Pixel)>(),
            Self::Canvas { layers, .. } | Self::Replace { layers, .. } => {
                layers.iter().map(|l| l.pixels.capacity() * 4).sum()
            }
            _ => 0,
        }
    }
    pub fn apply(&mut self, layers: &mut Vec<Layer>, width: &mut usize) {
        match self {
            Self::Canvas {
                layers: old,
                width: w,
            } => {
                std::mem::swap(layers, old);
                std::mem::swap(width, w);
            }
            Self::Name(i, v) => std::mem::swap(&mut layers[*i].name, v),
            Self::Visibility(i, v) => std::mem::swap(&mut layers[*i].visible, v),
            Self::Opacity(i, v) => std::mem::swap(&mut layers[*i].opacity, v),
            Self::Swap(a, b) => layers.swap(*a, *b),
            Self::Replace {
                start,
                count,
                layers: incoming,
            } => {
                let removed = *start..*start + *count;
                *count = incoming.len();
                *incoming = layers.splice(removed, std::mem::take(incoming)).collect();
            }
            Self::Pixels(_) => unreachable!("pixel edits require a target layer"),
        }
    }
}

struct Edit {
    change: Change,
    before: usize,
    after: usize,
    revision: u64,
}

#[derive(Default)]
pub struct History {
    undo: VecDeque<Edit>,
    redo: Vec<Edit>,
    pending: Vec<(u32, Pixel)>,
    layer: usize,
    touched: Vec<u64>,
    current: u64,
    saved: u64,
    next: u64,
}

impl History {
    pub fn revision(&self) -> u64 {
        self.current
    }
    pub fn mark_recovered(&mut self) {
        self.saved = u64::MAX;
    }
    pub fn record(&mut self, layer: usize, index: usize, before: Pixel) {
        self.layer = layer;
        let word = index / 64;
        if word >= self.touched.len() {
            self.touched.resize(word + 1, 0);
        }
        let bit = 1 << (index % 64);
        if self.touched[word] & bit == 0 {
            self.touched[word] |= bit;
            self.pending.push((index as u32, before));
        }
    }
    pub fn finish(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let pixels = std::mem::take(&mut self.pending);
        for &(index, _) in &pixels {
            self.touched[index as usize / 64] = 0;
        }
        self.commit(Change::Pixels(pixels), self.layer, self.layer);
    }
    pub fn commit(&mut self, change: Change, before: usize, after: usize) {
        self.undo.push_back(Edit {
            change,
            before,
            after,
            revision: self.current,
        });
        self.next += 1;
        self.current = self.next;
        self.redo.clear();
        self.trim();
    }
    fn trim(&mut self) {
        // Keep the newest action undoable even for a large flatten.
        let mut bytes: usize = self.undo.iter().map(|e| e.change.bytes()).sum();
        while self.undo.len() > 1 && (bytes > 128 * 1024 * 1024 || self.undo.len() > 1000) {
            bytes -= self.undo.pop_front().unwrap().change.bytes();
        }
    }
    pub fn extending_opacity(&self, layer: usize) -> bool {
        self.current != self.saved
            && self.redo.is_empty()
            && matches!(self.undo.back().map(|e|&e.change),Some(Change::Opacity(i,_)) if *i==layer)
    }
    pub fn modified(&self) -> bool {
        self.current != self.saved || !self.pending.is_empty()
    }
    pub fn mark_saved(&mut self) {
        self.finish();
        self.saved = self.current;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || !self.pending.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty() && self.pending.is_empty()
    }

    pub fn step(
        &mut self,
        redo: bool,
        layers: &mut Vec<Layer>,
        active: &mut usize,
        width: &mut usize,
        dirty: &mut Option<Region>,
    ) {
        self.finish();
        let Some(mut edit) = (if redo {
            self.redo.pop()
        } else {
            self.undo.pop_back()
        }) else {
            return;
        };
        *active = if redo { edit.after } else { edit.before };
        if let Change::Pixels(data) = &mut edit.change {
            for (index, value) in data {
                let i = *index as usize;
                std::mem::swap(value, &mut layers[*active].pixels[i]);
                let p = [i % *width, i / *width];
                Region::include(dirty, p, p);
            }
        } else {
            edit.change.apply(layers, width);
            *dirty = Some(Region {
                min: [0, 0],
                max: [*width - 1, layers[0].pixels.len() / *width - 1],
            });
        }
        std::mem::swap(&mut self.current, &mut edit.revision);
        if redo {
            self.undo.push_back(edit);
            self.trim();
        } else {
            self.redo.push(edit);
        }
    }
}
