use crate::{
    canvas::{self, SIZE, Zoom},
    icons::{self, TOOLS, Tool},
};
use eframe::egui::{self, Color32, Context, Frame, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

#[derive(Default)]
pub struct Rensance {
    zoom: Zoom,
    tool: Tool,
    foreground: Color32,
    background: Color32,
    about: bool,
    hide_tools: bool,
    hide_colors: bool,
}

impl Rensance {
    pub fn new(ctx: &Context) -> Self {
        ctx.set_theme(egui::ThemePreference::System);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            ctx.style_mut_of(theme, |style| {
                let v = &mut style.visuals;
                if !v.dark_mode {
                    v.panel_fill = Color32::from_rgb(236, 233, 216);
                }
                for w in [
                    &mut v.widgets.inactive,
                    &mut v.widgets.active,
                    &mut v.widgets.hovered,
                    &mut v.widgets.open,
                ] {
                    w.corner_radius = 0.into();
                }
            });
        }
        Self {
            foreground: Color32::BLACK,
            background: Color32::WHITE,
            ..Default::default()
        }
    }

    fn menus(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                pending(ui, &["New…", "Open…", "Save project…", "Export image…"]);
                ui.separator();
                if ui.button("Exit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                pending(ui, &["Undo", "Redo", "Cut", "Copy", "Paste"])
            });
            ui.menu_button("View", |ui| {
                ui.selectable_value(&mut self.zoom, Zoom::Fit, "Fit to window");
                for percent in [50, 100, 200, 400, 800] {
                    ui.selectable_value(
                        &mut self.zoom,
                        Zoom::Percent(percent),
                        format!("{percent}%"),
                    );
                }
                ui.separator();
                ui.toggle_value(&mut self.hide_tools, "Hide toolbox");
                ui.toggle_value(&mut self.hide_colors, "Hide colors");
            });
            ui.menu_button("Image", |ui| {
                pending(ui, &["Resize image…", "Canvas size…", "Crop to selection"])
            });
            ui.menu_button("Layers", |ui| {
                pending(ui, &["Add layer", "Delete layer", "Move up", "Move down"])
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About Rensance").clicked() {
                    self.about = true;
                    ui.close();
                }
            });
        });
    }

    fn toolbox(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(2., 2.);
        egui::Grid::new("tools")
            .spacing([2., 2.])
            .min_col_width(0.)
            .show(ui, |ui| {
                for (i, (tool, label)) in TOOLS.iter().enumerate() {
                    let selected = self.tool == *tool;
                    let response =
                        ui.add_sized([32., 32.], egui::Button::new("").selected(selected));
                    let r = response.rect;
                    let down = selected || response.is_pointer_button_down_on();
                    bevel(ui, r, down);
                    icons::draw(
                        ui.painter(),
                        r.center() + vec2(1., 1.) * if down { 1. } else { 0. },
                        *tool,
                        ui.visuals().strong_text_color(),
                    );
                    if response.clicked() {
                        self.tool = *tool;
                    }
                    response.on_hover_text(*label);
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
    }

    fn palette(&mut self, ui: &mut Ui) {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 42.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(46., 42.), Sense::hover());
                bevel(ui, r, true);
                for (offset, color) in [
                    (vec2(17., 14.), self.background),
                    (vec2(5., 4.), self.foreground),
                ] {
                    let swatch = Rect::from_min_size(r.min + offset, vec2(24., 24.));
                    ui.painter().rect_filled(swatch, 0., color);
                    bevel(ui, swatch, false);
                }
                let (palette, _) = ui.allocate_exact_size(vec2(306., 42.), Sense::hover());
                for (i, rgb) in PALETTE.iter().enumerate() {
                    let color = Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, *rgb as u8);
                    let offset = vec2((i % 14) as f32, (i / 14) as f32) * 22.;
                    let rect = Rect::from_min_size(palette.min + offset, vec2(20., 20.));
                    let response = ui.interact(rect, ui.id().with(i), Sense::click());
                    ui.painter().rect_filled(rect, 0., color);
                    bevel(ui, rect, true);
                    if response.clicked() {
                        self.foreground = color;
                    }
                    if response.secondary_clicked() {
                        self.background = color;
                    }
                    response.on_hover_text(format!(
                        "#{rgb:06X} · Left for foreground, right for background"
                    ));
                }
                ui.separator();
                egui::color_picker::color_edit_button_srgba(
                    ui,
                    &mut self.foreground,
                    egui::color_picker::Alpha::Opaque,
                )
                .on_hover_text("Choose a custom foreground color");
                ui.label("Custom color");
            },
        );
    }

    fn viewport(&self, ui: &mut Ui) -> (Option<(u32, u32)>, f32) {
        let available = ui.available_size();
        let size = self
            .zoom
            .display_size(available, ui.ctx().pixels_per_point());
        let scale = size.x / SIZE.x;
        let pixel = egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (area, _) =
                    ui.allocate_exact_size(size.max(ui.available_size()), Sense::hover());
                let paper = Rect::from_center_size(area.center(), size);
                ui.painter().rect_filled(
                    paper.translate(vec2(2., 2.)),
                    0.,
                    Color32::from_black_alpha(75),
                );
                ui.painter().rect_filled(paper, 0., Color32::WHITE);
                ui.painter().rect_stroke(
                    paper,
                    0.,
                    Stroke::new(1_f32, Color32::from_gray(72)),
                    StrokeKind::Outside,
                );
                ui.rect_contains_pointer(paper)
                    .then(|| ui.ctx().pointer_hover_pos())
                    .flatten()
                    .and_then(|p| canvas::pixel_at(paper, p))
            })
            .inner;
        (pixel, scale * ui.ctx().pixels_per_point())
    }
}

impl eframe::App for Rensance {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| self.menus(ui));
        if !self.hide_colors {
            egui::TopBottomPanel::bottom("colors")
                .frame(Frame::side_top_panel(&ctx.style()).inner_margin(6))
                .show(ctx, |ui| self.palette(ui));
        }
        if !self.hide_tools {
            egui::SidePanel::left("toolbox")
                .exact_width(78.)
                .resizable(false)
                .frame(Frame::side_top_panel(&ctx.style()).inner_margin(6))
                .show(ctx, |ui| self.toolbox(ui));
        }
        let workspace = if ctx.style().visuals.dark_mode {
            Color32::from_gray(47)
        } else {
            Color32::from_rgb(128, 137, 148)
        };
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                let space = vec2(ui.available_width(), ui.available_height() - 26.);
                let (pixel, zoom) = ui
                    .allocate_ui(space, |ui| {
                        Frame::NONE
                            .fill(workspace)
                            .inner_margin(12)
                            .show(ui, |ui| self.viewport(ui))
                            .inner
                    })
                    .inner;
                ui.horizontal(|ui| {
                    ui.add_space(6.);
                    let label = TOOLS.iter().find(|(t, _)| *t == self.tool).unwrap().1;
                    ui.label(format!("{label} · Preview only"));
                    if let Some((x, y)) = pixel {
                        ui.separator();
                        ui.label(format!("{x}, {y}"));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(6.);
                        ui.selectable_value(&mut self.zoom, Zoom::Percent(100), "100%");
                        ui.selectable_value(&mut self.zoom, Zoom::Fit, "Fit");
                        ui.label(format!("{:.0}%", zoom * 100.));
                        ui.separator();
                        ui.label(format!("{} × {} px", SIZE.x, SIZE.y));
                    });
                });
            });
        egui::Window::new("About Rensance")
            .open(&mut self.about)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading(concat!("Rensance ", env!("CARGO_PKG_VERSION")));
                ui.label("Desktop preview for quick edits and pixel art.");
                ui.label("Try the toolbox, colors and zoom.");
                ui.label("Drawing and file editing are still in development.");
            });
    }
}

fn pending(ui: &mut Ui, labels: &[&str]) {
    for label in labels {
        ui.add_enabled(false, egui::Button::new(*label))
            .on_disabled_hover_text("Coming in a later milestone");
    }
}

fn bevel(ui: &Ui, r: Rect, sunken: bool) {
    let mut light = Color32::from_white_alpha(180);
    let mut dark = Color32::from_black_alpha(145);
    if sunken {
        std::mem::swap(&mut light, &mut dark);
    }
    ui.painter().line(
        vec![r.left_bottom(), r.left_top(), r.right_top()],
        Stroke::new(1_f32, light),
    );
    ui.painter().line(
        vec![r.left_bottom(), r.right_bottom(), r.right_top()],
        Stroke::new(1_f32, dark),
    );
}

const PALETTE: [u32; 28] = [
    0x000000, 0x808080, 0x800000, 0x808000, 0x008000, 0x008080, 0x000080, 0x800080, 0x808040,
    0x004040, 0x0080ff, 0x004080, 0x4000ff, 0x804000, 0xffffff, 0xc0c0c0, 0xff0000, 0xffff00,
    0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xffff80, 0x00ff80, 0x80ffff, 0x8080ff, 0xff0080,
    0xff8040,
];
