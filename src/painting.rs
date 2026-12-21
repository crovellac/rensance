use crate::{
    canvas,
    document::{
        Document, Pixel, Point,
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
    stroke: Option<Stroke>,
}

impl Painting {
    pub fn new(document: Document) -> Self {
        Self {
            document,
            texture: None,
            stroke: None,
        }
    }
    pub fn dimensions(&self) -> egui::Vec2 {
        egui::vec2(self.document.width as f32, self.document.height as f32)
    }
    pub fn finish(&mut self) {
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
                        && bounds.contains(pos)
                        && matches!(button, PointerButton::Primary | PointerButton::Secondary) =>
                    {
                        let Some(start) = canvas::pixel_at(dimensions, paper, pos) else {
                            continue;
                        };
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
                                    button,
                                    start,
                                    last: start,
                                    color,
                                    mode: brush.mode,
                                    diameter: brush.diameter,
                                    last_spray: now,
                                    cursor: start,
                                };
                                stroke.draw(&mut self.document, start, now, true);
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
                        let clipped = bounds
                            .clamp(pos)
                            .min(egui::pos2(paper.max.x.next_down(), paper.max.y.next_down()));
                        let point =
                            canvas::pixel_at(dimensions, paper, clipped).unwrap_or(stroke.last);
                        stroke.draw(&mut self.document, point, now, false);
                        if let Some(shift) = release {
                            if let Some(figure) = stroke.figure(&self.document, shift) {
                                self.document.figure(figure);
                            }
                            self.finish();
                        } else if !bounds.contains(pos) && !matches!(stroke.mode, Mode::Shape(..)) {
                            self.finish();
                        }
                    }
                    _ => {}
                }
            }
            if let Some(stroke) = &mut self.stroke {
                if !input.pointer.button_down(stroke.button) {
                    self.finish();
                } else if matches!(stroke.mode, Mode::Spray(_)) {
                    stroke.draw(&mut self.document, stroke.cursor, now, false);
                }
            }
        });
        if self
            .stroke
            .as_ref()
            .is_some_and(|s| matches!(s.mode, Mode::Spray(_)))
        {
            response
                .ctx
                .request_repaint_after(Duration::from_millis(36));
        }
        picked
    }

    fn preview(&self, ui: &Ui, paper: Rect) {
        let Some(figure) = self
            .stroke
            .as_ref()
            .and_then(|s| s.figure(&self.document, ui.input(|i| i.modifiers.shift)))
        else {
            return;
        };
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
    pub fn render(&mut self, ui: &Ui, paper: Rect) {
        let options = TextureOptions {
            minification: egui::TextureFilter::Linear,
            ..TextureOptions::NEAREST
        };
        if let Some((region, bytes)) = self.document.take_update() {
            let image = ColorImage::from_rgba_premultiplied(region.size(), &bytes);
            if let Some(texture) = &mut self.texture {
                texture.set_partial(region.min, image, options);
            } else {
                self.texture = Some(ui.ctx().load_texture("document", image, options));
            }
        }
        if let Some(texture) = &self.texture {
            ui.painter().image(
                texture.id(),
                paper,
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
        }
        self.preview(ui, paper);
    }
}
