mod marquee;
use crate::{
    canvas,
    document::{
        Document, Pixel, Point, Region,
        tools::{Figure, Shape},
    },
};
use eframe::egui::{
    self, ColorImage, Event, PointerButton, Rect, Response, TextureHandle, TextureOptions, Ui,
};
use std::time::Duration;

#[derive(Clone, Copy)]
pub enum Mode {
    Pencil,
    Brush,
    Spray(u32),
    Fill(u8),
    Dropper,
    Shape(Shape, bool),
}

#[derive(Clone, Copy)]
pub struct Brush {
    pub primary: Pixel,
    pub secondary: Pixel,
    pub diameter: u32,
    pub mode: Mode,
}

struct Stroke {
    origin: egui::Pos2,
    previous: egui::Pos2,
    visible: bool,
    button: PointerButton,
    start: Point,
    last: Point,
    color: Pixel,
    diameter: u32,
    mode: Mode,
    last_spray: f64,
    cursor: Point,
}

impl Stroke {
    fn figure(&self, doc: &Document, shift: bool) -> Option<Figure> {
        if !self.visible {
            return None;
        }
        let Mode::Shape(kind, filled) = self.mode else {
            return None;
        };
        let mut figure = Figure {
            kind,
            start: self.start,
            end: self.last,
            width: self.diameter,
            filled,
            color: self.color,
        };
        if shift {
            figure.constrain(doc);
        }
        Some(figure)
    }

    fn draw(&mut self, doc: &mut Document, point: Point, now: f64, initial: bool) {
        self.cursor = point;
        match self.mode {
            Mode::Pencil => doc.line(self.last, point, self.diameter, self.color),
            Mode::Brush if initial || point != self.last => {
                doc.brush(self.last, point, self.diameter, self.color)
            }
            Mode::Spray(density) => {
                let dx = point.0 as f32 - self.last.0 as f32;
                let dy = point.1 as f32 - self.last.1 as f32;
                let steps = (dx.hypot(dy) / (self.diameter as f32 * 0.3).max(1.)).floor() as u32;
                if steps == 0 && !initial && now - self.last_spray < 0.035 {
                    return;
                }
                let count = steps.max(1);
                for i in 1..=count {
                    let t = i as f32 / count as f32;
                    let pos = (
                        (self.last.0 as f32 + t * dx).round() as u32,
                        (self.last.1 as f32 + t * dy).round() as u32,
                    );
                    doc.spray(pos, self.diameter, density, self.color);
                }
                self.last_spray = now;
            }
            _ => {}
        }
        self.last = point;
    }
}

#[derive(Default)]
pub struct Painting {
    pub document: Document,
    texture: Option<TextureHandle>,
    checker: Option<TextureHandle>,
    stroke: Option<Stroke>,
    drag: Option<marquee::Drag>,
}

impl Painting {
    pub fn new(document: Document) -> Self {
        Self {
            document,
            texture: None,
            checker: None,
            stroke: None,
            drag: None,
        }
    }
    pub fn dimensions(&self) -> egui::Vec2 {
        egui::vec2(self.document.width as f32, self.document.height as f32)
    }
    pub fn is_drawing(&self) -> bool {
        self.stroke.is_some()
    }
    pub fn finish(&mut self) {
        self.cancel_drag();
        self.stroke = None;
        self.document.history.finish();
    }

    /// Shape drags are provisional until release. Other strokes write directly
    /// to the document and group all samples into one history entry.
    pub fn input(
        &mut self,
        response: &Response,
        paper: Rect,
        brush: Option<Brush>,
    ) -> Option<(PointerButton, Pixel)> {
        let Some(brush) = brush else {
            self.finish();
            return None;
        };
        let bounds = paper.intersect(response.interact_rect);
        let owns_press = response.is_pointer_button_down_on()
            || response.clicked()
            || response.secondary_clicked()
            || response.drag_stopped();
        let dimensions = self.dimensions();
        let mut picked = None;
        response.ctx.input(|input| {
            let now = input.time;
            for event in &input.events {
                match *event {
                    Event::PointerButton {
                        pos,
                        button,
                        pressed: true,
                        ..
                    } if owns_press
                        && self.stroke.is_none()
                        && response.interact_rect.contains(pos)
                        && matches!(button, PointerButton::Primary | PointerButton::Secondary) =>
                    {
                        let inside = canvas::pixel_at(dimensions, paper, pos).is_some();
                        if !inside && matches!(brush.mode, Mode::Dropper | Mode::Fill(_)) {
                            continue;
                        }
                        let start = canvas::clamped_pixel(dimensions, paper, bounds, pos);
                        let color = if button == PointerButton::Primary {
                            brush.primary
                        } else {
                            brush.secondary
                        };
                        match brush.mode {
                            Mode::Dropper => picked = Some((button, self.document.sample(start))),
                            Mode::Fill(tolerance) => {
                                self.document.fill(start, color, tolerance);
                                self.finish();
                            }
                            _ => {
                                let mut stroke = Stroke {
                                    origin: pos,
                                    previous: pos,
                                    visible: inside,
                                    button,
                                    start,
                                    last: start,
                                    color,
                                    mode: brush.mode,
                                    diameter: brush.diameter,
                                    last_spray: now,
                                    cursor: start,
                                };
                                if inside {
                                    stroke.draw(&mut self.document, start, now, true);
                                }
                                self.stroke = Some(stroke);
                            }
                        }
                    }
                    Event::PointerGone
                    | Event::WindowFocused(false)
                    | Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        ..
                    } => self.finish(),
                    Event::PointerMoved(pos)
                    | Event::PointerButton {
                        pos,
                        pressed: false,
                        ..
                    } => {
                        let Some(stroke) = &mut self.stroke else {
                            continue;
                        };
                        let release = if let Event::PointerButton {
                            button, modifiers, ..
                        } = event
                        {
                            if *button != stroke.button {
                                continue;
                            }
                            Some(modifiers.shift)
                        } else {
                            None
                        };
                        let pixel = |p| canvas::clamped_pixel(dimensions, paper, bounds, p);
                        match stroke.mode {
                            Mode::Shape(Shape::Line, _) => {
                                let span = canvas::clip_segment(bounds, stroke.origin, pos);
                                stroke.visible = span.is_some();
                                if let Some((a, b)) = span {
                                    stroke.start = pixel(a);
                                    stroke.last = pixel(b);
                                }
                            }
                            Mode::Shape(..) => {
                                stroke.visible =
                                    Rect::from_two_pos(stroke.origin, pos).intersects(bounds);
                                stroke.last = pixel(pos);
                            }
                            _ => {
                                if let Some((a, b)) =
                                    canvas::clip_segment(bounds, stroke.previous, pos)
                                {
                                    if !stroke.visible {
                                        stroke.last = pixel(a);
                                        stroke.draw(&mut self.document, stroke.last, now, true);
                                    }
                                    stroke.draw(&mut self.document, pixel(b), now, false);
                                }
                                stroke.visible = bounds.contains(pos);
                                stroke.previous = pos;
                            }
                        }
                        if let Some(shift) = release {
                            if let Some(figure) = stroke.figure(&self.document, shift) {
                                self.document.figure(figure);
                            }
                            self.finish();
                        }
                    }
                    _ => {}
                }
            }
            if let Some(stroke) = &mut self.stroke {
                if !input.pointer.button_down(stroke.button) {
                    self.finish();
                } else if stroke.visible && matches!(stroke.mode, Mode::Spray(_)) {
                    stroke.draw(&mut self.document, stroke.cursor, now, false);
                }
            }
        });
        if self
            .stroke
            .as_ref()
            .is_some_and(|s| s.visible && matches!(s.mode, Mode::Spray(_)))
        {
            response
                .ctx
                .request_repaint_after(Duration::from_millis(36));
        }
        picked
    }

    fn preview(&self, figure: Figure, ui: &Ui, paper: Rect) {
        let scale = paper.size() / self.dimensions();
        let [r, g, b, _] = figure.color;
        let color = egui::Color32::from_rgb(r, g, b);
        let painter = ui.painter().with_clip_rect(paper);
        let mut mesh = egui::Mesh::default();
        figure.spans(
            (self.document.width, self.document.height),
            |row, left, right| {
                let min = paper.min + egui::vec2(left as f32, row as f32) * scale;
                let size = egui::vec2((right - left) as f32, 1.) * scale;
                mesh.add_colored_rect(Rect::from_min_size(min, size), color);
            },
        );
        painter.add(mesh);
    }
    pub fn render(&mut self, ui: &Ui, paper: Rect, caption: Option<&crate::caption::Caption>) {
        let options = TextureOptions {
            minification: egui::TextureFilter::Linear,
            ..TextureOptions::NEAREST
        };
        let figure = self
            .stroke
            .as_ref()
            .and_then(|s| s.figure(&self.document, ui.input(|i| i.modifiers.shift)));
        let doc = &mut self.document;
        let simple = doc.selection.is_none()
            && doc.active + 1 == doc.layers.len()
            && doc.layers[doc.active].opacity == 100;
        // Opaque top-layer previews can use a mesh. Otherwise replace only
        // the preview runs in the display buffer, never in history or storage.
        let mut spans = Vec::new();
        let mut bounds = None;
        if !simple && let Some(shape) = figure {
            shape.spans((doc.width, doc.height), |row, left, right| {
                if left < right {
                    let (x, y, end) = (left as usize, row as usize, right as usize);
                    Region::include(&mut bounds, [x, y], [end - 1, y]);
                    spans.push((x, y, end));
                }
            });
        }
        if let Some(area) = &bounds {
            doc.invalidate(area);
        }
        if let Some((region, mut bytes)) = doc.take_update() {
            if let (Some(area), Some(shape)) = (bounds, figure) {
                let stride = region.size()[0];
                for (left, y, right) in spans {
                    for x in left..right {
                        if !doc.selected(x, y) {
                            continue;
                        }
                        let offset = ((y - region.min[1]) * stride + x - region.min[0]) * 4;
                        bytes[offset..offset + 4]
                            .copy_from_slice(&doc.preview_pixel(y * doc.width + x, shape.color));
                    }
                }
                // The next frame must restore the old preview, including on Escape.
                doc.invalidate(&area);
            }
            if doc.has_paste() {
                let mask = self
                    .drag
                    .as_ref()
                    .filter(|d| d.moving)
                    .map(|d| &d.mask)
                    .or(doc.selection.as_ref())
                    .unwrap();
                doc.preview_paste(mask, &region, &mut bytes);
            } else if let Some(drag) = &self.drag {
                drag.preview(doc, &region, &mut bytes);
            }
            if let Some(caption) = caption {
                caption.preview(doc, &region, &mut bytes);
            }
            let image = ColorImage::from_rgba_unmultiplied(region.size(), &bytes);
            if let Some(texture) = &mut self.texture {
                if texture.size() != [doc.width, doc.height] {
                    texture.set(image, options);
                } else {
                    texture.set_partial(region.min, image, options);
                }
            } else {
                self.texture = Some(ui.ctx().load_texture("document", image, options));
            }
        }
        let checker = self.checker.get_or_insert_with(|| {
            let a = egui::Color32::from_gray(238);
            let b = egui::Color32::from_gray(194);
            ui.ctx().load_texture(
                "transparency",
                ColorImage::new([2, 2], vec![a, b, b, a]),
                TextureOptions::NEAREST_REPEAT,
            )
        });
        ui.painter().image(
            checker.id(),
            paper,
            Rect::from_min_size(egui::Pos2::ZERO, paper.size() / 16.),
            egui::Color32::WHITE,
        );
        if let Some(texture) = &self.texture {
            ui.painter().image(
                texture.id(),
                paper,
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
        }
        if simple && let Some(shape) = figure {
            self.preview(shape, ui, paper);
        }
    }
}
