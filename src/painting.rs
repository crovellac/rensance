use crate::{
    canvas,
    document::{Document, Pixel, Point},
};
use eframe::egui::{
    self, ColorImage, Event, PointerButton, Rect, Response, TextureHandle, TextureOptions, Ui,
};

#[derive(Clone, Copy)]
pub struct Brush {
    pub primary: Pixel,
    pub secondary: Pixel,
    pub diameter: u32,
}

#[derive(Default)]
pub struct Painting {
    pub document: Document,
    texture: Option<TextureHandle>,
    stroke: Option<(PointerButton, Point)>,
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

    /// Consume all intermediate pointer samples, including clicks that begin
    /// and end within one frame. Never start a line from an outside drag.
    pub fn input(&mut self, response: &Response, paper: Rect, brush: Option<Brush>) {
        let Some(brush) = brush else {
            self.finish();
            return;
        };
        let bounds = paper.intersect(response.interact_rect);
        let owns_press = response.is_pointer_button_down_on()
            || response.clicked()
            || response.secondary_clicked()
            || response.drag_stopped();
        response.ctx.input(|input| {
            for event in &input.events {
                let pos = match *event {
                    Event::PointerButton {
                        pos,
                        button,
                        pressed: true,
                        ..
                    } if owns_press
                        && self.stroke.is_none()
                        && matches!(button, PointerButton::Primary | PointerButton::Secondary) =>
                    {
                        if bounds.contains(pos)
                            && let Some(pixel) = canvas::pixel_at(self.dimensions(), paper, pos)
                        {
                            self.stroke = Some((button, pixel));
                        }
                        pos
                    }
                    Event::PointerMoved(pos) => pos,
                    Event::PointerButton {
                        pos,
                        button,
                        pressed: false,
                        ..
                    } if self.stroke.is_some_and(|s| s.0 == button) => pos,
                    Event::PointerGone | Event::WindowFocused(false) => {
                        self.finish();
                        continue;
                    }
                    _ => continue,
                };
                if let Some((button, last)) = self.stroke {
                    let color = if button == PointerButton::Primary {
                        brush.primary
                    } else {
                        brush.secondary
                    };
                    let clipped = bounds
                        .clamp(pos)
                        .min(egui::pos2(paper.max.x.next_down(), paper.max.y.next_down()));
                    let point = canvas::pixel_at(self.dimensions(), paper, clipped).unwrap_or(last);
                    self.document.line(last, point, brush.diameter, color);
                    self.stroke = if bounds.contains(pos)
                        && !matches!(event, Event::PointerButton { pressed: false, .. })
                    {
                        Some((button, point))
                    } else {
                        None
                    };
                    if self.stroke.is_none() {
                        self.finish();
                    }
                }
            }
            if self.stroke.is_some_and(|s| !input.pointer.button_down(s.0)) {
                self.finish();
            }
        });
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
    }
}
