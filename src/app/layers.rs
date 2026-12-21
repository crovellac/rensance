use super::{Rensance, commands::Dialog};
use crate::document::{Layer, layers::Action};
use Action::*;
use eframe::egui::{self, Color32, ColorImage, Rect, Sense, TextureHandle, Ui, vec2};

const ACTIONS: [(Action, &str); 7] = [
    (Add, "Add layer"),
    (Duplicate, "Duplicate"),
    (Delete, "Delete"),
    (Up, "Move up"),
    (Down, "Move down"),
    (Merge, "Merge down"),
    (Flatten, "Flatten image…"),
];

#[derive(Default)]
pub(super) struct Panel {
    pub hidden: bool,
    thumbnails: Vec<Thumbnail>,
    dragging_opacity: bool,
}

#[derive(Default)]
struct Thumbnail {
    texture: Option<TextureHandle>,
    image: Option<ColorImage>,
}

impl Thumbnail {
    fn draw(&mut self, ui: &mut Ui, layer: &Layer, width: usize, height: usize) -> bool {
        let (rect, response) = ui.allocate_exact_size(vec2(46., 32.), Sense::click());
        if ui.is_rect_visible(rect) {
            let ratio = (46. / width as f32).min(32. / height as f32);
            let w = (width as f32 * ratio).round().max(1.) as usize;
            let h = (height as f32 * ratio).round().max(1.) as usize;
            let mut pixels = Vec::with_capacity(w * h);
            for y in 0..h {
                for x in 0..w {
                    let i =
                        ((2 * y + 1) * height / (2 * h)) * width + (2 * x + 1) * width / (2 * w);
                    let [r, g, b, a] = layer.pixels[i];
                    let bg = if (x / 4 + y / 4) % 2 == 0 { 235 } else { 186 };
                    let mix = |v: u8| ((v as u32 * a as u32 + bg * (255 - a as u32)) / 255) as u8;
                    pixels.push(Color32::from_rgb(mix(r), mix(g), mix(b)));
                }
            }
            let image = ColorImage::new([w, h], pixels);
            if self.image.as_ref() != Some(&image) {
                self.texture = Some(ui.ctx().load_texture(
                    "layer preview",
                    image.clone(),
                    egui::TextureOptions::NEAREST,
                ));
                self.image = Some(image);
            }
            ui.painter().image(
                self.texture.as_ref().unwrap().id(),
                Rect::from_center_size(rect.center(), vec2(w as f32, h as f32)),
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        response.clicked()
    }
}

impl Rensance {
    fn rename_layer(&mut self) {
        self.dialog = Some(Dialog::Rename(self.painting.document.layer_name().into()));
    }
    fn action_button(&mut self, ui: &mut Ui, action: Action, label: &str) -> bool {
        let allowed = self.painting.document.allowed(action);
        let response = ui.add_enabled(allowed, egui::Button::new(label));
        if response.clicked() {
            self.painting.finish();
            if action == Flatten {
                self.dialog = Some(Dialog::Flatten);
            } else {
                self.painting.document.action(action);
            }
            return true;
        }
        if !allowed {
            let hint = match action {
                Add | Duplicate => "Layer storage limit reached",
                Merge => "Select a visible layer with a visible layer below it",
                Delete => "Keep at least one layer",
                _ => "Unavailable for this layer",
            };
            response.on_disabled_hover_text(hint);
        } else if action == Merge {
            response.on_hover_text("Merge into the layer below");
        }
        false
    }
    pub(super) fn layer_menu(&mut self, ui: &mut Ui) {
        for (action, label) in ACTIONS {
            if self.action_button(ui, action, label) {
                ui.close();
            }
        }
        if ui.button("Rename…").clicked() {
            self.rename_layer();
            ui.close();
        }
        let doc = &mut self.painting.document;
        if ui
            .button(if doc.layers[doc.active].visible {
                "Hide layer"
            } else {
                "Show layer"
            })
            .clicked()
        {
            doc.visibility(doc.active);
            ui.close();
        }
        ui.separator();
        ui.toggle_value(&mut self.panel.hidden, "Hide layers panel");
    }

    pub(super) fn layer_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.strong("Layers");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("×")
                    .on_hover_text("Hide layers panel")
                    .clicked()
                {
                    self.panel.hidden = true;
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            self.action_button(ui, Add, "+ Add");
            self.action_button(ui, Duplicate, "Duplicate");
            self.action_button(ui, Delete, "Delete");
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            self.action_button(ui, Up, "Up");
            self.action_button(ui, Down, "Down");
            if ui.button("Rename…").clicked() {
                self.rename_layer();
            }
            self.action_button(ui, Merge, "Merge");
        });
        ui.separator();
        let doc = &mut self.painting.document;
        let mut opacity = doc.layers[doc.active].opacity;
        ui.horizontal(|ui| {
            ui.label("Opacity");
            ui.spacing_mut().slider_width = 86.;
            let r = ui.add(egui::Slider::new(&mut opacity, 0..=100).suffix("%"));
            if r.changed() {
                doc.opacity(opacity, self.panel.dragging_opacity);
                self.panel.dragging_opacity = r.dragged();
            }
            if !r.dragged() {
                self.panel.dragging_opacity = false;
            }
        });
        ui.separator();
        self.panel
            .thumbnails
            .resize_with(doc.layers.len(), Thumbnail::default);
        let mut rename = false;
        egui::ScrollArea::vertical()
            .id_salt("layer list")
            .show(ui, |ui| {
                for i in (0..doc.layers.len()).rev() {
                    let selected = doc.active == i;
                    let fill = if selected {
                        ui.visuals().selection.bg_fill
                    } else {
                        Color32::TRANSPARENT
                    };
                    egui::Frame::NONE.fill(fill).inner_margin(3).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.;
                            let mut visible = doc.layers[i].visible;
                            if ui
                                .checkbox(&mut visible, "")
                                .on_hover_text("Show or hide layer")
                                .changed()
                            {
                                doc.visibility(i);
                            }
                            let layer = &doc.layers[i];
                            let clicked =
                                self.panel.thumbnails[i].draw(ui, layer, doc.width, doc.height);
                            let name = ui
                                .add_sized(
                                    [ui.available_width(), 32.],
                                    egui::Label::new(&layer.name)
                                        .truncate()
                                        .sense(Sense::click()),
                                )
                                .on_hover_text(&layer.name);
                            if clicked || name.clicked() {
                                doc.select(i);
                            }
                            rename |= name.double_clicked();
                        });
                    });
                }
            });
        if rename {
            self.rename_layer();
        }
    }
}
