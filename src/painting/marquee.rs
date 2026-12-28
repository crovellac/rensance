use super::*;
use crate::document::{layers::over, selection::Selection};
use egui::{Color32, Stroke as Pen, vec2};

pub(super) struct Drag {
    anchor: Point,
    origin: egui::Pos2,
    visible: bool,
    pub(super) moving: bool,
    path: Option<Vec<Point>>,
    pub(super) mask: Selection,
}

impl Drag {
    fn invalidate(&self, doc: &mut Document) {
        if self.moving {
            doc.invalidate(&self.mask.bounds());
            if let Some(s) = &doc.selection {
                doc.invalidate(&s.bounds());
            }
        }
    }

    /// Render the source hole and destination from the unmodified layer.
    pub(super) fn preview(&self, doc: &Document, region: &Region, bytes: &mut [u8]) {
        let Some(source) = &doc.selection else { return };
        if !self.moving {
            return;
        }
        let dest = &self.mask;
        let stride = region.size()[0];
        let mut set = |x: usize, y: usize, color: Pixel| {
            if x < region.min[0] || y < region.min[1] || x > region.max[0] || y > region.max[1] {
                return;
            }
            let start = ((y - region.min[1]) * stride + x - region.min[0]) * 4;
            bytes[start..start + 4].copy_from_slice(&doc.preview_pixel(y * doc.width + x, color));
        };
        for (y, r) in source.runs() {
            for x in r {
                set(x, y, source.under(x, y));
            }
        }
        for (y, r) in dest.runs() {
            for x in r {
                let ink = source.ink(doc, x - dest.x + source.x, y - dest.y + source.y);
                let base = if source.contains(x, y) {
                    source.under(x, y)
                } else {
                    doc.pixels()[y * doc.width + x]
                };
                set(x, y, over(base, ink, 100));
            }
        }
    }
}

impl Painting {
    pub fn cancel_drag(&mut self) -> bool {
        if let Some(drag) = self.drag.take() {
            drag.invalidate(&mut self.document);
            true
        } else {
            false
        }
    }

    pub fn selection_input(&mut self, response: &Response, paper: Rect, oval: bool, lasso: bool) {
        let bounds = paper.intersect(response.interact_rect);
        let owns =
            response.is_pointer_button_down_on() || response.clicked() || response.drag_stopped();
        let dimensions = self.dimensions();
        // Let egui distinguish a click from a replacement drag, even when
        // a small pointer wobble crosses a pixel boundary.
        if response.clicked_by(PointerButton::Primary)
            && let Some(mask) = &self.document.selection
            && let Some(pos) = response.interact_pointer_pos()
            && !canvas::pixel_at(dimensions, paper, pos)
                .is_some_and(|(x, y)| mask.contains(x as usize, y as usize))
        {
            self.cancel_drag();
            self.document.commit_paste();
            self.document.selection = None;
            response.ctx.request_repaint();
            return;
        }
        let mut changed = false;
        response.ctx.input(|input| {
            for event in &input.events {
                let (pos, release, shift) = match *event {
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers,
                    } if owns && response.interact_rect.contains(pos) => {
                        let anchor = canvas::clamped_pixel(dimensions, paper, bounds, pos);
                        let doc = &self.document;
                        let layer = &doc.layers[doc.active];
                        let inside = doc
                            .selection
                            .as_ref()
                            .filter(|s| s.contains(anchor.0 as usize, anchor.1 as usize));
                        let visible = canvas::pixel_at(dimensions, paper, pos).is_some();
                        let moving = visible
                            && inside.is_some()
                            && !modifiers.alt
                            && layer.visible
                            && layer.opacity > 0;
                        let mask = if moving {
                            inside.unwrap().clone()
                        } else {
                            Selection::shape(anchor, anchor, oval)
                        };
                        changed = true;
                        self.drag = Some(Drag {
                            anchor,
                            origin: pos,
                            visible,
                            moving,
                            path: (lasso && !moving).then(|| vec![anchor]),
                            mask,
                        });
                        continue;
                    }
                    Event::PointerMoved(pos) => (pos, false, input.modifiers.shift),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers,
                    } => (pos, true, modifiers.shift),
                    Event::PointerGone | Event::WindowFocused(false) => {
                        self.cancel_drag();
                        continue;
                    }
                    _ => continue,
                };
                let Some(drag) = &mut self.drag else { continue };
                if !drag.moving && drag.path.is_none() {
                    drag.visible = Rect::from_two_pos(drag.origin, pos).intersects(bounds);
                } else if !drag.visible
                    && let Some((entry, _)) = canvas::clip_segment(bounds, drag.origin, pos)
                {
                    drag.visible = true;
                    drag.path = Some(vec![canvas::clamped_pixel(
                        dimensions, paper, bounds, entry,
                    )]);
                }
                if !drag.visible {
                    if release {
                        self.drag = None;
                    }
                    continue;
                }
                let point = canvas::clamped_pixel(dimensions, paper, bounds, pos);
                changed = true;
                let start = drag.anchor;
                let doc = &mut self.document;
                if drag.moving {
                    drag.invalidate(doc);
                    let Some(source) = &doc.selection else {
                        self.drag = None;
                        continue;
                    };
                    drag.mask = source.shifted(
                        point.0 as i32 - start.0 as i32,
                        point.1 as i32 - start.1 as i32,
                        doc,
                    );
                    let original = (source.x, source.y);
                    drag.invalidate(doc);
                    if release && original != (drag.mask.x, drag.mask.y) {
                        doc.move_selection(drag.mask.clone());
                    }
                } else if let Some(path) = &mut drag.path {
                    if path.last() != Some(&point) {
                        path.push(point);
                    }
                    if release {
                        doc.commit_paste();
                        doc.selection = Selection::lasso(path);
                    }
                } else {
                    let mut figure = Figure {
                        start,
                        end: point,
                        kind: Shape::Rectangle,
                        width: 1,
                        filled: true,
                        color: [0; 4],
                    };
                    if shift {
                        figure.constrain(doc);
                    }
                    drag.mask = Selection::shape(start, figure.end, oval);
                    if release {
                        doc.commit_paste();
                        doc.selection = Some(drag.mask.clone());
                    }
                }
                if release {
                    self.drag = None;
                }
            }
            if !input.pointer.primary_down() {
                self.cancel_drag();
            }
        });
        if changed {
            response.ctx.request_repaint();
        }
    }

    pub fn visible_selection(&self) -> Option<&Selection> {
        self.drag
            .as_ref()
            .filter(|d| d.visible)
            .map(|d| &d.mask)
            .or(self.document.selection.as_ref())
    }

    pub fn marquee(&self, ui: &Ui, paper: Rect) {
        if let Some(path) = self.drag.as_ref().and_then(|drag| drag.path.as_ref()) {
            let scale = paper.size() / self.dimensions();
            let points: Vec<_> = path
                .iter()
                .map(|&(x, y)| paper.min + vec2(x as f32 + 0.5, y as f32 + 0.5) * scale)
                .collect();
            if points.len() > 1 {
                let painter = ui.painter().with_clip_rect(paper);
                painter.add(egui::Shape::line(
                    points.clone(),
                    Pen::new(3_f32, Color32::WHITE),
                ));
                painter.add(egui::Shape::line(points, Pen::new(1_f32, Color32::BLACK)));
            }
            return;
        }
        let Some(mask) = self.visible_selection() else {
            return;
        };
        let painter = ui.painter().with_clip_rect(paper.expand(1.));
        let scale = paper.size() / self.dimensions();
        let origin = paper.min + vec2(mask.x as f32, mask.y as f32) * scale;
        let phase = ui.input(|i| (i.time * 12. % 8.) as f32);
        let mut lines = Vec::new();
        mask.edges(|x, y, u, v| {
            let a = origin + vec2(x as f32, y as f32) * scale;
            let b = origin + vec2(u as f32, v as f32) * scale;
            if !painter.clip_rect().intersects(Rect::from_two_pos(a, b)) {
                return;
            }
            lines.push(egui::Shape::line_segment(
                [a, b],
                Pen::new(1.5_f32, Color32::WHITE),
            ));
            // Use the dominant axis so narrow steps on either diagonal
            // keep animating instead of cancelling each other out.
            let direction = if x == u { vec2(0., 1.) } else { vec2(1., 0.) };
            let length = (b - a).length();
            let mut start = -(a.to_vec2().dot(direction) + phase).rem_euclid(8.);
            while start < length {
                let end = (start + 4.).min(length);
                if end > 0. {
                    lines.push(egui::Shape::line_segment(
                        [a + direction * start.max(0.), a + direction * end],
                        Pen::new(1.5_f32, Color32::BLACK),
                    ));
                }
                start += 8.;
            }
        });
        painter.extend(lines);
        ui.ctx().request_repaint_after(Duration::from_millis(85));
    }
}
