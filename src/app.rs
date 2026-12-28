mod canvas_size;
mod clipboard;
mod commands;
mod desktop;
mod layers;
mod text;
use crate::{
    canvas::{self, Zoom},
    document::tools::Shape,
    icons::{self, TOOLS, Tool},
    painting::{Brush, Mode, Painting},
};
use eframe::egui::{self, Color32, Context, Frame, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

#[derive(Default)]
pub struct Rensance {
    path: Option<std::path::PathBuf>,
    dialog: Option<commands::Dialog>,
    closing: bool,
    data_dir: Option<std::path::PathBuf>,
    preferences: crate::session::Preferences,
    recovery: Option<crate::session::Recovery>,
    warning: Option<String>,
    new_size: (u32, u32),
    zoom: Zoom,
    canvas_drag: Option<egui::Pos2>,
    zoom_anchor: Option<egui::Vec2>,
    painting: Painting,
    text: text::Editor,
    panel: layers::Panel,
    clipboard: clipboard::Images,
    pencil_size: u32,
    eraser_size: u32,
    brush_size: u32,
    spray_size: u32,
    density: u32,
    tolerance: u8,
    shape_size: u32,
    filled: bool,
    lasso: bool,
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
            new_size: (
                crate::document::WIDTH as u32,
                crate::document::HEIGHT as u32,
            ),
            foreground: Color32::BLACK,
            pencil_size: 1,
            eraser_size: 12,
            brush_size: 12,
            spray_size: 32,
            density: 24,
            shape_size: 3,
            background: Color32::WHITE,
            ..Default::default()
        }
    }

    fn menus(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| self.command_menu(ui, true));
            ui.menu_button("Edit", |ui| {
                self.command_menu(ui, false);
                ui.separator();
                if ui.button("Preferences…").clicked() {
                    self.dialog = Some(commands::Dialog::Preferences(self.preferences));
                    ui.close();
                }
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
                ui.toggle_value(&mut self.panel.hidden, "Hide layers panel");
            });
            ui.menu_button("Image", |ui| {
                self.image_menu(ui);
                if ui.button("Extend canvas…").clicked() {
                    self.finish_text(true);
                    self.painting.finish();
                    self.dialog = Some(commands::Dialog::Extend(
                        crate::document::margins::Margins {
                            top: 100,
                            ..Default::default()
                        },
                    ));
                    ui.close();
                }
                self.crop_button(ui);
            });
            ui.add_enabled_ui(!self.text.active(), |ui| {
                ui.menu_button("Layers", |ui| self.layer_menu(ui));
            });
            ui.menu_button("Help", |ui| {
                if ui
                    .add(egui::Button::new("Keyboard shortcuts").shortcut_text("F1"))
                    .clicked()
                {
                    self.dialog = Some(commands::Dialog::Keys);
                    ui.close();
                }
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
                    if response.clicked() && !selected {
                        self.finish_text(true);
                        self.painting.finish();
                        self.painting.document.commit_paste();
                        self.tool = *tool;
                    }
                    response.on_hover_text(format!("{} ({})", label, tool.key().name()));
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

    fn settings(&mut self, ui: &mut Ui) {
        if self.tool == Tool::Text {
            return self.text_settings(ui);
        }
        ui.horizontal(|ui| {
            let label = TOOLS.iter().find(|(t, _)| *t == self.tool).unwrap().1;
            ui.strong(label);
            ui.separator();
            match self.tool {
                Tool::Pencil
                | Tool::Eraser
                | Tool::Brush
                | Tool::Spray
                | Tool::Line
                | Tool::Rectangle
                | Tool::Ellipse => {
                    let size = match self.tool {
                        Tool::Pencil => &mut self.pencil_size,
                        Tool::Eraser => &mut self.eraser_size,
                        Tool::Brush => &mut self.brush_size,
                        Tool::Spray => &mut self.spray_size,
                        _ => &mut self.shape_size,
                    };
                    let closed = matches!(self.tool, Tool::Rectangle | Tool::Ellipse);
                    ui.label("Size");
                    ui.add_enabled(
                        !closed || !self.filled,
                        egui::Slider::new(size, 1..=64).suffix(" px"),
                    );
                    if closed {
                        ui.selectable_value(&mut self.filled, false, "Outline");
                        ui.selectable_value(&mut self.filled, true, "Filled");
                        ui.separator();
                        ui.label(if self.tool == Tool::Ellipse {
                            "Shift for circle"
                        } else {
                            "Shift for square"
                        });
                    } else if self.tool == Tool::Line {
                        ui.label("Shift to snap to 45°");
                    } else if self.tool == Tool::Spray {
                        ui.label("Density");
                        ui.add(egui::Slider::new(&mut self.density, 1..=100));
                    } else {
                        for n in [1, 3, 5, 10, 20] {
                            if ui.selectable_label(*size == n, n.to_string()).clicked() {
                                *size = n;
                            }
                        }
                    }
                }
                Tool::Fill => {
                    ui.label("Tolerance");
                    ui.add(egui::Slider::new(&mut self.tolerance, 0..=255))
                        .on_hover_text(
                            "Maximum difference per RGBA channel from the clicked pixel",
                        );
                    ui.label("0 matches the exact color");
                }
                Tool::Dropper => {
                    ui.label("Left-click for foreground, right-click for background.");
                }
                Tool::Select | Tool::OvalSelect => {
                    if self.tool == Tool::OvalSelect {
                        ui.selectable_value(&mut self.lasso, false, "Ellipse");
                        ui.selectable_value(&mut self.lasso, true, "Lasso");
                        ui.separator();
                    }
                    if let Some(s) = self.painting.visible_selection() {
                        ui.label(format!("{} × {} px", s.width, s.height));
                        ui.label(if self.painting.document.has_paste() {
                            "Drag to move · Click outside or Esc to place · Delete to cancel"
                        } else {
                            "Drag to move · Alt to replace · Esc to clear"
                        });
                    } else {
                        ui.label(if self.tool == Tool::OvalSelect && self.lasso {
                            "Drag a freehand outline. Release to close."
                        } else if self.tool == Tool::OvalSelect {
                            "Drag to select · Shift for a circle"
                        } else {
                            "Drag to select · Shift for a square"
                        });
                    }
                }
                Tool::Hand => {
                    ui.label("Drag to pan a zoomed canvas.");
                }
                Tool::Zoom => {
                    ui.label("Left-click to zoom in, right-click to zoom out.");
                }
                Tool::Text => unreachable!(),
            }
        });
    }

    fn brush(&self) -> Option<Brush> {
        let (mode, diameter) = match self.tool {
            Tool::Pencil => (Mode::Pencil, self.pencil_size),
            Tool::Eraser => (Mode::Pencil, self.eraser_size),
            Tool::Brush => (Mode::Brush, self.brush_size),
            Tool::Spray => (Mode::Spray(self.density), self.spray_size),
            Tool::Line => (Mode::Shape(Shape::Line, false), self.shape_size),
            Tool::Rectangle => (Mode::Shape(Shape::Rectangle, self.filled), self.shape_size),
            Tool::Ellipse => (Mode::Shape(Shape::Ellipse, self.filled), self.shape_size),
            Tool::Fill => (Mode::Fill(self.tolerance), 1),
            Tool::Dropper => (Mode::Dropper, 1),
            _ => return None,
        };
        let ink = |color: Color32| {
            if self.tool == Tool::Eraser {
                [0; 4]
            } else {
                color.to_array()
            }
        };
        Some(Brush {
            primary: ink(self.foreground),
            secondary: ink(self.background),
            mode,
            diameter,
        })
    }

    fn viewport(&mut self, ui: &mut Ui) -> (Option<(u32, u32)>, f32) {
        use egui::{CursorIcon, emath::GuiRounding, scroll_area::ScrollSource};
        let available = ui.available_size();
        let ppp = ui.ctx().pixels_per_point();
        let dimensions = self.painting.dimensions();
        let grip = vec2(14., 14.);
        let size =
            self.zoom
                .display_size(dimensions, (available - grip * 2.).max(vec2(1., 1.)), ppp);
        let scale = size.x / dimensions.x;
        let hand = self.tool == Tool::Hand;
        let selecting = matches!(self.tool, Tool::Select | Tool::OvalSelect);
        let layer = &self.painting.document.layers[self.painting.document.active];
        let brush = if self.tool == Tool::Dropper || (layer.visible && layer.opacity > 0) {
            self.brush()
        } else {
            None
        };
        let mut scroll = egui::ScrollArea::both()
            .scroll_source(ScrollSource {
                drag: false,
                ..Default::default()
            })
            .animated(false)
            .auto_shrink([false, false]);
        if let Some(anchor) = self.zoom_anchor.take() {
            scroll = scroll.scroll_offset(
                (anchor * size - available * 0.5)
                    .clamp(egui::Vec2::ZERO, (size - available).max(egui::Vec2::ZERO)),
            );
        }
        let pixel = scroll
            .show(ui, |ui| {
                let (area, response) = ui.allocate_exact_size(
                    (size + grip).max(ui.available_size()),
                    Sense::click_and_drag(),
                );
                if hand && response.dragged() {
                    ui.scroll_with_delta(response.drag_delta());
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                let room = area.size() - size;
                let origin = (area.min + (room * 0.5).min(room - grip)).round_to_pixels(ppp);
                let paper = Rect::from_min_size(origin, size);
                let pixel = response
                    .hover_pos()
                    .and_then(|pos| canvas::pixel_at(dimensions, paper, pos));
                if pixel.is_some() {
                    ui.ctx().set_cursor_icon(match self.tool {
                        Tool::Hand if response.dragged() => CursorIcon::Grabbing,
                        Tool::Hand => CursorIcon::Grab,
                        Tool::Zoom => CursorIcon::ZoomIn,
                        Tool::Text => CursorIcon::Text,
                        _ if selecting
                            && pixel.is_some_and(|(x, y)| {
                                self.painting
                                    .document
                                    .selection
                                    .as_ref()
                                    .is_some_and(|s| s.contains(x as usize, y as usize))
                            }) =>
                        {
                            CursorIcon::Move
                        }
                        _ if selecting || brush.is_some() => CursorIcon::Crosshair,
                        _ => CursorIcon::Default,
                    });
                }
                if self.tool == Tool::Zoom
                    && let Some((x, y)) = pixel
                    && (response.clicked() || response.secondary_clicked())
                {
                    let current = scale * ppp * 100.;
                    let levels = [50, 100, 200, 400, 800];
                    let next = if response.clicked() {
                        levels.into_iter().find(|&z| z as f32 > current + 0.01)
                    } else {
                        levels
                            .into_iter()
                            .rev()
                            .find(|&z| (z as f32) < current - 0.01)
                    };
                    if let Some(next) = next {
                        self.zoom = Zoom::Percent(next);
                        self.zoom_anchor = Some(vec2(x as f32 + 0.5, y as f32 + 0.5) / dimensions);
                        ui.ctx().request_repaint();
                    }
                }
                if self.tool == Tool::Text {
                    self.text_input(&response, pixel);
                } else if selecting {
                    self.painting.selection_input(
                        &response,
                        paper,
                        self.tool == Tool::OvalSelect,
                        self.tool == Tool::OvalSelect && self.lasso,
                    );
                } else if let Some((button, [r, g, b, _])) =
                    self.painting.input(&response, paper, brush)
                {
                    let color = Color32::from_rgb(r, g, b);
                    if button == egui::PointerButton::Primary {
                        self.foreground = color;
                    } else {
                        self.background = color;
                    }
                    ui.ctx().request_repaint();
                }
                ui.painter().rect_filled(
                    paper.translate(vec2(2., 2.)),
                    0.,
                    Color32::from_black_alpha(75),
                );
                self.painting.render(ui, paper, self.text.preview.as_ref());
                self.text_marker(ui, paper);
                ui.painter().rect_stroke(
                    paper,
                    0.,
                    Stroke::new(1_f32, Color32::from_gray(72)),
                    StrokeKind::Outside,
                );
                self.painting.marquee(ui, paper);
                self.canvas_handle(ui, paper);
                pixel
            })
            .inner;
        (pixel, scale * ui.ctx().pixels_per_point())
    }
}

impl eframe::App for Rensance {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.shortcuts(ctx);
        egui::TopBottomPanel::top("menu").show(ctx, |ui| self.menus(ui));
        egui::TopBottomPanel::top("settings").show(ctx, |ui| self.settings(ui));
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
        if !self.panel.hidden {
            egui::SidePanel::right("layers")
                .exact_width(208.)
                .resizable(false)
                .frame(Frame::side_top_panel(&ctx.style()).inner_margin(6))
                .show(ctx, |ui| {
                    if self.text.active() {
                        ui.disable();
                    }
                    self.layer_panel(ui)
                });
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
                            .inner_margin(3)
                            .show(ui, |ui| self.viewport(ui))
                            .inner
                    })
                    .inner;
                ui.horizontal(|ui| {
                    ui.add_space(6.);
                    let layer = &self.painting.document.layers[self.painting.document.active];
                    if !layer.visible || layer.opacity == 0 {
                        ui.label("Hidden");
                    } else if ui.available_width() > 540. {
                        ui.add(
                            egui::Label::new(layer.name.chars().take(18).collect::<String>())
                                .truncate(),
                        )
                        .on_hover_text(&layer.name);
                    }
                    ui.label(if self.painting.document.modified() {
                        "Modified"
                    } else {
                        "Ready"
                    });
                    if ui.available_width() > 310.
                        && let Some((x, y)) = pixel
                    {
                        ui.separator();
                        ui.label(format!("{x}, {y}"));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(6.);
                        ui.selectable_value(&mut self.zoom, Zoom::Percent(100), "100%");
                        ui.selectable_value(&mut self.zoom, Zoom::Fit, "Fit");
                        ui.label(format!("{:.0}%", zoom * 100.));
                        ui.separator();
                        ui.label(format!(
                            "{} × {} px",
                            self.painting.document.width, self.painting.document.height
                        ));
                    });
                });
            });
        egui::Window::new("About Rensance")
            .open(&mut self.about)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading(concat!("Rensance ", env!("CARGO_PKG_VERSION")));
                ui.label("Quick edits and pixel art.");
                ui.label("Drag to draw shapes. Press Escape to cancel a shape.");
                ui.label("Rensance projects, PNG, JPEG, static GIF and TIFF");
            });
        self.show_dialog(ctx);
        self.maintain_recovery(ctx);
        let name = self
            .path
            .as_deref()
            .and_then(|p| p.file_name())
            .unwrap_or("Untitled".as_ref())
            .to_string_lossy();
        let mark = if self.painting.document.modified() {
            "*"
        } else {
            ""
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{mark}{name} - Rensance"
        )));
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

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, Pos2, pos2};

    fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Default::default(),
        }
    }

    fn frame(app: &mut Rensance, ctx: &Context, events: Vec<Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500., 400.))),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| {
                    app.viewport(ui);
                });
        })
    }

    #[test]
    fn outside_click_deselects_but_outside_drag_replaces() {
        use crate::document::selection::Selection;
        for tool in [Tool::Select, Tool::OvalSelect] {
            let ctx = Context::default();
            let mut app = Rensance::new(&ctx);
            app.painting = Painting::new(crate::document::Document::blank(80, 60));
            app.tool = tool;
            app.zoom = Zoom::Percent(800);
            let mask = Selection::shape((1, 1), (11, 11), tool == Tool::OvalSelect);
            // The oval's bounding-box corner is outside its actual mask.
            let start = if tool == Tool::OvalSelect {
                pos2(12., 12.)
            } else {
                pos2(124., 12.)
            };
            let left = PointerButton::Primary;
            frame(&mut app, &ctx, vec![]);
            let press = || vec![Event::PointerMoved(start), button(start, left, true)];
            app.painting.document.selection = Some(mask.clone());
            frame(&mut app, &ctx, press());
            frame(&mut app, &ctx, vec![button(start, left, false)]);
            assert!(app.painting.visible_selection().is_none());

            app.painting.document.selection = Some(mask);
            frame(&mut app, &ctx, press());
            let end = start + vec2(32., 24.);
            frame(
                &mut app,
                &ctx,
                vec![Event::PointerMoved(end), button(end, left, false)],
            );
            let replacement = app.painting.visible_selection().unwrap();
            assert_eq!((replacement.width, replacement.height), (5, 4));
            assert!(!app.painting.document.history.modified());
        }
    }

    #[test]
    fn selecting_and_canceling_a_move_does_not_change_pixels_or_history() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.painting = Painting::new(crate::document::Document::blank(80, 60));
        app.tool = Tool::OvalSelect;
        app.zoom = Zoom::Percent(800);
        frame(&mut app, &ctx, vec![]);
        let left = PointerButton::Primary;
        let start = pos2(12., 12.);
        let end = pos2(92., 52.);
        frame(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(start), button(start, left, true)],
        );
        let mut release = button(end, left, false);
        if let Event::PointerButton { modifiers, .. } = &mut release {
            modifiers.shift = true;
        }
        frame(&mut app, &ctx, vec![Event::PointerMoved(end), release]);
        let mask = app.painting.visible_selection().unwrap();
        assert_eq!((mask.x, mask.y, mask.width, mask.height), (1, 1, 11, 11));
        assert!(!mask.contains(1, 1));
        let mid = pos2(52., 52.);
        let dest = pos2(180., 52.);
        frame(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(mid), button(mid, left, true)],
        );
        frame(&mut app, &ctx, vec![Event::PointerMoved(dest)]);
        assert_eq!(app.painting.visible_selection().unwrap().x, 17);
        assert_eq!(app.painting.document.sample((6, 6)), [0; 4]);
        assert!(app.painting.cancel_drag());
        frame(&mut app, &ctx, vec![button(dest, left, false)]);
        assert_eq!(app.painting.visible_selection().unwrap().x, 1);
        assert!(!app.painting.document.history.can_undo());
    }

    #[test]
    fn shape_preview_cancel_commit_and_pick_at_800_percent() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.painting = Painting::new(crate::document::Document::blank(80, 60));
        app.zoom = Zoom::Percent(800);
        app.tool = Tool::Ellipse;
        app.foreground = Color32::RED;
        app.shape_size = 1;
        frame(&mut app, &ctx, vec![]);
        let start = pos2(12., 12.);
        let end = pos2(92., 92.);
        let press = || {
            vec![
                Event::PointerMoved(start),
                button(start, PointerButton::Primary, true),
            ]
        };
        frame(&mut app, &ctx, press());
        frame(&mut app, &ctx, vec![Event::PointerMoved(end)]);
        assert!(!app.painting.document.history.modified());
        assert_eq!(app.painting.document.sample((6, 1)), [0; 4]);
        frame(
            &mut app,
            &ctx,
            vec![
                Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                },
                button(end, PointerButton::Primary, false),
            ],
        );
        assert!(!app.painting.document.history.can_undo());
        frame(&mut app, &ctx, press());
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(end),
                button(end, PointerButton::Primary, false),
            ],
        );
        assert_eq!(app.painting.document.sample((6, 1)), [255, 0, 0, 255]);
        assert_eq!(app.painting.document.sample((6, 6)), [0; 4]);
        app.tool = Tool::Dropper;
        let top = pos2(52., 12.);
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(top),
                button(top, PointerButton::Secondary, true),
                button(top, PointerButton::Secondary, false),
            ],
        );
        assert_eq!(app.background, Color32::RED);
        app.painting.document.step(false);
        assert!(!app.painting.document.history.modified());
    }

    #[test]
    fn magnify_and_pan_without_painting() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.tool = Tool::Zoom;
        frame(&mut app, &ctx, vec![]);
        let center = pos2(250., 200.);
        let left = PointerButton::Primary;
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(center),
                button(center, left, true),
                button(center, left, false),
            ],
        );
        assert!(app.zoom == Zoom::Percent(50));
        app.tool = Tool::Hand;
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![button(center, left, true)]);
        let end = pos2(200., 200.);
        frame(&mut app, &ctx, vec![Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, left, false)]);
        app.tool = Tool::Pencil;
        frame(&mut app, &ctx, vec![]);
        let out = frame(
            &mut app,
            &ctx,
            vec![button(end, left, true), button(end, left, false)],
        );
        let min = out
            .textures_delta
            .set
            .iter()
            .find_map(|(_, d)| d.pos)
            .unwrap();
        // The point under the hand should have followed the drag.
        assert!(min[0].abs_diff(640) < 5, "{min:?}");
    }

    #[test]
    fn paint_at_eight_times_zoom() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.zoom = Zoom::Percent(800);
        app.background = Color32::RED;
        frame(&mut app, &ctx, vec![]);
        let start = pos2(12., 12.);
        let end = pos2(92., 92.);
        let result = frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(start),
                button(start, PointerButton::Primary, true),
            ],
        );
        assert!(
            result
                .textures_delta
                .set
                .iter()
                .any(|(_, d)| d.pos == Some([1, 1]))
        );
        let result = frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(end),
                button(end, PointerButton::Primary, false),
            ],
        );
        let (_, delta) = result
            .textures_delta
            .set
            .iter()
            .find(|(_, d)| d.pos == Some([1, 1]))
            .unwrap();
        let egui::ImageData::Color(image) = &delta.image;
        assert_eq!(image.size, [11, 11]);
        for y in 0..11 {
            for x in 0..11 {
                assert_eq!(
                    image[(x, y)],
                    if x == y {
                        Color32::BLACK
                    } else {
                        Color32::TRANSPARENT
                    }
                );
            }
        }
        for (tool, button_id, color) in [
            (Tool::Pencil, PointerButton::Secondary, Color32::RED),
            (Tool::Eraser, PointerButton::Primary, Color32::TRANSPARENT),
        ] {
            app.tool = tool;
            app.eraser_size = 1;
            let result = frame(
                &mut app,
                &ctx,
                vec![button(end, button_id, true), button(end, button_id, false)],
            );
            let (_, delta) = result
                .textures_delta
                .set
                .iter()
                .find(|(_, d)| d.pos == Some([11, 11]))
                .unwrap();
            let egui::ImageData::Color(image) = &delta.image;
            assert_eq!(image.pixels, [color]);
        }
    }

    #[test]
    fn corner_drag_resizes_only_on_release() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.painting = Painting::new(crate::document::Document::blank(100, 80));
        app.zoom = Zoom::Percent(200);
        frame(&mut app, &ctx, vec![]);
        let start = pos2(357., 287.);
        let end = start + vec2(32., -24.);
        let left = PointerButton::Primary;
        frame(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(start), button(start, left, true)],
        );
        frame(&mut app, &ctx, vec![Event::PointerMoved(end)]);
        assert_eq!(app.painting.dimensions(), vec2(100., 80.));
        frame(&mut app, &ctx, vec![button(end, left, false)]);
        assert_eq!(app.painting.dimensions(), vec2(116., 68.));
        app.painting.document.step(false);
        assert!(!app.painting.document.history.modified());
    }

    #[test]
    fn freehand_mode_uses_pointer_path() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.painting = Painting::new(crate::document::Document::blank(80, 60));
        app.zoom = Zoom::Percent(800);
        app.tool = Tool::OvalSelect;
        app.lasso = true;
        let left = PointerButton::Primary;
        frame(&mut app, &ctx, vec![]);
        let start = pos2(12., 12.);
        let end = pos2(12., 92.);
        frame(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(start), button(start, left, true)],
        );
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(pos2(92., 12.)),
                Event::PointerMoved(end),
            ],
        );
        frame(&mut app, &ctx, vec![button(end, left, false)]);
        let mask = app.painting.visible_selection().unwrap();
        assert!(mask.contains(2, 2));
        assert!(!mask.contains(9, 9));
    }

    fn workspace_drag(app: &mut Rensance, ctx: &Context, from: Pos2, to: Pos2) {
        let left = PointerButton::Primary;
        frame(app, ctx, vec![]);
        frame(
            app,
            ctx,
            vec![Event::PointerMoved(from), button(from, left, true)],
        );
        frame(app, ctx, vec![Event::PointerMoved(to)]);
        frame(app, ctx, vec![button(to, left, false)]);
    }

    #[test]
    fn outside_drags_cover_top_strip_and_cross_both_edges() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.painting = Painting::new(crate::document::Document::blank(100, 80));
        app.zoom = Zoom::Percent(200);
        app.tool = Tool::Select;
        // Paper spans [150,350) x [120,280).
        workspace_drag(&mut app, &ctx, pos2(120., 90.), pos2(390., 159.));
        let s = app.painting.visible_selection().unwrap();
        assert_eq!((s.x, s.y, s.width, s.height), (0, 0, 100, 20));
        for tool in [Tool::Line, Tool::Pencil, Tool::Brush] {
            app.painting = Painting::new(crate::document::Document::blank(100, 80));
            app.tool = tool;
            app.shape_size = 1;
            workspace_drag(&mut app, &ctx, pos2(110., 90.), pos2(380., 90.));
            assert!(!app.painting.document.modified());
            workspace_drag(&mut app, &ctx, pos2(120., 161.), pos2(390., 161.));
            for x in 0..100 {
                assert_ne!(
                    app.painting.document.sample((x, 20))[3],
                    0,
                    "{tool:?} at {x}"
                );
            }
        }
    }

    #[test]
    fn click_outside_places_paste_once() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.painting = Painting::new(crate::document::Document::blank(100, 80));
        app.zoom = Zoom::Percent(200);
        app.tool = Tool::Select;
        app.painting
            .document
            .paste(
                crate::document::selection::Patch {
                    width: 10,
                    height: 10,
                    pixels: vec![[255; 4]; 100],
                },
                None,
                8192,
            )
            .unwrap();
        workspace_drag(&mut app, &ctx, pos2(250., 200.), pos2(280., 200.));
        assert!(app.painting.document.has_paste());
        assert_eq!(app.painting.document.sample((65, 40)), [0; 4]);
        workspace_drag(&mut app, &ctx, pos2(165., 125.), pos2(165., 125.));
        assert!(!app.painting.document.has_paste());
        assert!(app.painting.visible_selection().is_none());
        assert_eq!(app.painting.document.sample((65, 40)), [255; 4]);
        app.painting.document.step(false);
        assert!(!app.painting.document.modified());
    }
}
