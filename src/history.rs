//! A stroke keeps each pixel's original value once. Swapping in place makes
//! the same record usable for redo without retaining two copies.
use crate::document::Pixel;
use std::collections::VecDeque;

#[derive(Default)]
struct Edit {
    pixels: Vec<(u32, Pixel)>,
    revision: u64,
}

#[derive(Default)]
pub struct History {
    undo: VecDeque<Edit>,
    redo: Vec<Edit>,
    pending: Edit,
    touched: Vec<u64>,
    current: u64,
    saved: u64,
    next: u64,
}

impl History {
    pub fn record(&mut self, index: usize, before: Pixel) {
        let word = index / 64;
        if word >= self.touched.len() {
            self.touched.resize(word + 1, 0);
        }
        let bit = 1 << (index % 64);
        if self.touched[word] & bit == 0 {
            self.touched[word] |= bit;
            self.pending.pixels.push((index as u32, before));
        }
    }

    pub fn finish(&mut self) {
        if self.pending.pixels.is_empty() {
            return;
        }
        let mut edit = std::mem::take(&mut self.pending);
        for &(index, _) in &edit.pixels {
            self.touched[index as usize / 64] = 0;
        }
        edit.revision = self.current;
        self.next += 1;
        self.current = self.next;
        self.redo.clear();
        self.undo.push_back(edit);
        // 16 million 8-byte records, plus small per-action overhead.
        let mut allocated: usize = self.undo.iter().map(|e| e.pixels.capacity()).sum();
        while allocated > 16 * 1024 * 1024 || self.undo.len() > 1000 {
            allocated -= self.undo.pop_front().unwrap().pixels.capacity();
        }
    }

    pub fn modified(&self) -> bool {
        self.current != self.saved || !self.pending.pixels.is_empty()
    }
    pub fn mark_saved(&mut self) {
        self.finish();
        self.saved = self.current;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || !self.pending.pixels.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty() && self.pending.pixels.is_empty()
    }

    pub fn step(&mut self, redo: bool, pixels: &mut [Pixel], mut changed: impl FnMut(usize)) {
        self.finish();
        let Some(mut edit) = (if redo {
            self.redo.pop()
        } else {
            self.undo.pop_back()
        }) else {
            return;
        };
        for (index, value) in &mut edit.pixels {
            std::mem::swap(value, &mut pixels[*index as usize]);
            changed(*index as usize);
        }
        std::mem::swap(&mut self.current, &mut edit.revision);
        if redo {
            self.undo.push_back(edit)
        } else {
            self.redo.push(edit)
        }
    }
}
