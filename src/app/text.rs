use super::*;
use crate::{
    caption::{Caption, Fonts, StyleOptions},
    document::Point,
};
use cosmic_text::Align;
use egui::{Id, PointerButton};

#[derive(Default)]
pub(super) struct Editor {
    fonts: Option<Fonts>,
    loading: Option<std::sync::mpsc::Receiver<Fonts>>,
    style: StyleOptions,
    text: String,
    origin: Option<Point>,
    dirty: bool,
    pub preview: Option<Caption>,
    serial: u64,
}

impl Editor {
    pub fn active(&self) -> bool {
        self.origin.is_some()
    }
    fn id(&self) -> Id {
        Id::new(("caption", self.serial))
    }
}

impl Rensance {
    pub(super) fn finish_text(&mut self, commit: bool) {
        if !self.text.active() {
            return;
        }
        if let Some(caption) = self.text.preview.take() {
            let doc = &mut self.painting.document;
            doc.invalidate(&caption.bounds);
            if commit {
                doc.apply_caption(&caption);
            }
        }
        self.text.text.clear();
        self.text.origin = None;
        self.text.serial += 1;
    }

    pub(super) fn text_settings(&mut self, ui: &mut Ui) {
        let editor = &mut self.text;
        let fonts = editor.fonts.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            editor.loading = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(Fonts::new(true));
                ctx.request_repaint();
            });
            Fonts::new(false)
        });
        if let Some(rx) = &editor.loading
            && let Ok(loaded) = rx.try_recv()
        {
            if editor.origin.is_none()
                && editor.style.family.is_empty()
                && let Some(family) = ["Arial", "Liberation Sans", "DejaVu Sans"]
                    .into_iter()
                    .find(|family| loaded.families.iter().any(|name| name == family))
            {
                editor.style.family = family.to_string();
            }
            *fonts = loaded;
            editor.dirty = true;
            editor.loading = None;
        }
        let style = &mut editor.style;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Text");
            if editor.loading.is_some() {
                ui.spinner().on_hover_text("Loading system fonts…");
            }
            egui::ComboBox::from_id_salt("font")
                .width(170.)
                .truncate()
                .selected_text(if style.family.is_empty() {
                    "Sans Serif"
                } else {
                    &style.family
                })
                .show_ui(ui, |ui| {
                    editor.dirty |= ui
                        .selectable_value(&mut style.family, String::new(), "Sans Serif")
                        .changed();
                    for family in &fonts.families {
                        if ui
                            .selectable_label(style.family == *family, family)
                            .clicked()
                        {
                            style.family.clone_from(family);
                            editor.dirty = true;
                        }
                    }
                });
            editor.dirty |= ui
                .add(
                    egui::DragValue::new(&mut style.size)
                        .range(1..=512)
                        .suffix(" px"),
                )
                .changed();
            editor.dirty |= ui
                .toggle_value(&mut style.bold, egui::RichText::new("B").strong())
                .on_hover_text("Bold")
                .changed();
            editor.dirty |= ui
                .toggle_value(&mut style.italic, egui::RichText::new("I").italics())
                .on_hover_text("Italic")
                .changed();
            ui.separator();
            for (align, label) in [
                (Align::Left, "Left"),
                (Align::Center, "Center"),
                (Align::Right, "Right"),
            ] {
                editor.dirty |= ui
                    .selectable_value(&mut style.align, align, label)
                    .changed();
            }
        });
        let layer = &self.painting.document.layers[self.painting.document.active];
        if !layer.visible || layer.opacity == 0 {
            ui.label("Choose a visible layer to add text.");
            return;
        }
        let mut finish = None;
        ui.horizontal(|ui| {
            let active = editor.active();
            let id = editor.id();
            let width = (ui.available_width() - 205.).max(100.);
            ui.add_enabled_ui(active, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(width);
                    egui::ScrollArea::vertical().max_height(42.).show(ui, |ui| {
                        editor.dirty |= ui
                            .add(
                                egui::TextEdit::multiline(&mut editor.text)
                                    .id(id)
                                    .desired_width(width)
                                    .desired_rows(2)
                                    .char_limit(4096)
                                    .hint_text(if active {
                                        "Type a caption here"
                                    } else {
                                        "Click the canvas to place text"
                                    }),
                            )
                            .changed();
                    });
                });
            });
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!editor.text.trim().is_empty(), egui::Button::new("Apply"))
                        .on_hover_text("Ctrl/Cmd + Enter")
                        .clicked()
                    {
                        finish = Some(true);
                    }
                    if ui
                        .add_enabled(active, egui::Button::new("Cancel"))
                        .on_hover_text("Escape")
                        .clicked()
                    {
                        finish = Some(false);
                    }
                });
                ui.small("Click or drag to position text");
            });
        });
        if let Some(commit) = finish {
            self.finish_text(commit);
        }
    }

    pub(super) fn text_input(&mut self, response: &egui::Response, pixel: Option<Point>) {
        let doc = &mut self.painting.document;
        let layer = &doc.layers[doc.active];
        if !layer.visible || layer.opacity == 0 {
            return;
        }
        let editor = &mut self.text;
        if (response.clicked()
            || response.dragged_by(PointerButton::Primary)
            || response.drag_stopped_by(PointerButton::Primary))
            && let Some(point) = pixel
        {
            editor.dirty |= editor.origin != Some(point);
            editor.origin = Some(point);
            response.ctx.memory_mut(|m| m.request_focus(editor.id()));
        }
        let Some(point) = editor.origin else {
            return;
        };
        let color = self.foreground.to_array();
        if editor.dirty {
            if let Some(old) = editor.preview.take() {
                doc.invalidate(&old.bounds);
            }
            if !editor.text.is_empty() {
                let caption = editor.fonts.as_mut().unwrap().rasterize(
                    &editor.style,
                    &editor.text,
                    point,
                    color,
                    doc,
                );
                doc.invalidate(&caption.bounds);
                editor.preview = Some(caption);
            }
            editor.dirty = false;
        } else if let Some(caption) = &mut editor.preview
            && caption.color != color
        {
            caption.color = color;
            doc.invalidate(&caption.bounds);
        }
    }

    pub(super) fn text_marker(&self, ui: &Ui, paper: Rect) {
        if self.text.text.is_empty()
            && let Some((x, y)) = self.text.origin
        {
            let scale = paper.size() / self.painting.dimensions();
            let p = paper.min + vec2(x as f32, y as f32) * scale;
            let painter = ui.painter().with_clip_rect(paper);
            let line = [p, p + vec2(0., self.text.style.size as f32 * scale.y)];
            painter.line_segment(line, Stroke::new(3_f32, Color32::WHITE));
            painter.line_segment(line, Stroke::new(1_f32, Color32::from_rgb(0, 95, 200)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        document::{Document, margins::Margins},
        files,
    };

    #[test]
    fn cancel_then_export_caption_above_original() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        let image = vec![[16, 34, 64, 255]; 200 * 80];
        app.painting = Painting::new(Document::from_pixels(200, 80, image.clone()));
        app.painting
            .document
            .extend_canvas(
                Margins {
                    top: 64,
                    ..Default::default()
                },
                8192,
            )
            .unwrap();
        let mut fonts = Fonts::new(false);
        for commit in [false, true] {
            app.text.origin = Some((6, 0));
            app.text.text = "Hello".into();
            app.text.preview = Some(fonts.rasterize(
                &app.text.style,
                &app.text.text,
                (6, 0),
                [0, 0, 0, 255],
                &app.painting.document,
            ));
            app.finish_text(commit);
            assert!(!app.text.active());
            assert!(app.text.preview.is_none());
            assert_eq!(
                app.painting.document.pixels()[..200 * 64]
                    .iter()
                    .any(|p| *p != [255; 4]),
                commit
            );
        }
        let doc = &mut app.painting.document;
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("caption.png");
        files::save(&path, doc).unwrap();
        let decoded = image::open(path).unwrap().into_rgba8();
        assert_eq!(decoded.dimensions(), (200, 144));
        assert_eq!(decoded.as_raw(), doc.pixels().as_flattened());
        assert_eq!(&doc.pixels()[200 * 64..], image);
        doc.step(false);
        assert_eq!(doc.height, 144);
        doc.step(false);
        assert_eq!(doc.pixels(), image);
    }
}
