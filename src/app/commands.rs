use super::{Painting, Rensance, Zoom};
use crate::document::transform::Transform;
use crate::project::is_project;
use crate::{document::Document, files};
use eframe::egui::{self, Context, Key, KeyboardShortcut, Modifiers, Ui, ViewportCommand};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Command {
    New,
    Open,
    OpenLayer,
    Save,
    SaveAs,
    Export,
    Exit,
    Undo,
    Redo,
    Cut,
    CopyImage,
    Paste,
    PasteLayer,
    Delete,
    SelectAll,
    Deselect,
    Invert,
    Crop,
    ResizeImage,
    Apply(Transform),
}
use Command::*;

pub(super) enum Dialog {
    Changes(Command),
    Recover,
    Keys,
    Preferences(crate::session::Preferences),
    Resize {
        width: u32,
        height: u32,
        locked: bool,
        smooth: bool,
    },
    Rename(String),
    Flatten,
    Dimensions(u32, u32),
    Canvas(usize, usize, crate::document::margins::Edges),
    Extend(crate::document::margins::Margins),
    FirstImage(Box<Document>, Option<String>),
    Overwrite(PathBuf, bool, Option<Command>),
    Error(String),
}

const FILE: [(Command, &str, Key, bool); 6] = [
    (New, "New…", Key::N, false),
    (Open, "Open…", Key::O, false),
    (OpenLayer, "Open as Layer…", Key::O, true),
    (Save, "Save", Key::S, false),
    (SaveAs, "Save As…", Key::S, true),
    (Export, "Export copy…", Key::E, false),
];
const EDIT: [(Command, &str, Key, bool); 10] = [
    (Undo, "Undo", Key::Z, false),
    (Redo, "Redo", Key::Y, false),
    (Cut, "Cut", Key::X, false),
    (CopyImage, "Copy", Key::C, false),
    (PasteLayer, "Paste as Layer", Key::V, true),
    (Paste, "Paste", Key::V, false),
    (Delete, "Delete selection", Key::Delete, false),
    (SelectAll, "Select all", Key::A, false),
    (Deselect, "Deselect", Key::D, false),
    (Invert, "Invert selection", Key::I, true),
];
fn shortcut(key: Key, shift: bool) -> KeyboardShortcut {
    let modifiers = if key == Key::Delete {
        Modifiers::NONE
    } else {
        Modifiers {
            shift,
            ..Modifiers::COMMAND
        }
    };
    KeyboardShortcut::new(modifiers, key)
}

impl Rensance {
    fn enabled(&self, cmd: Command) -> bool {
        let doc = &self.painting.document;
        let history = &doc.history;
        let layer = &doc.layers[doc.active];
        match cmd {
            Undo => doc.has_paste() || history.can_undo(),
            Redo => !doc.has_paste() && history.can_redo(),
            Cut | Delete => doc.selection.is_some() && layer.visible && layer.opacity > 0,
            Deselect | Invert | Crop => doc.selection.is_some(),
            _ => true,
        }
    }

    pub(super) fn command_menu(&mut self, ui: &mut Ui, file: bool) {
        let entries: &[_] = if file { &FILE } else { &EDIT };
        for &(cmd, title, key, shift) in entries {
            if matches!(cmd, Cut | SelectAll) {
                ui.separator();
            }
            let button = egui::Button::new(title)
                .shortcut_text(ui.ctx().format_shortcut(&shortcut(key, shift)));
            if ui.add_enabled(self.enabled(cmd), button).clicked() {
                self.request(cmd, ui.ctx());
                ui.close();
            }
        }
        if file {
            ui.separator();
            if ui.button("Exit").clicked() {
                self.request(Exit, ui.ctx());
                ui.close();
            }
        }
    }

    pub(super) fn image_menu(&mut self, ui: &mut Ui) {
        let resize = egui::Button::new("Resize image…")
            .shortcut_text(ui.ctx().format_shortcut(&shortcut(Key::R, false)));
        if ui.add(resize).clicked() {
            self.request(ResizeImage, ui.ctx());
            ui.close();
        }
        if ui.button("Canvas size…").clicked() {
            let doc = &self.painting.document;
            self.dialog = Some(Dialog::Canvas(doc.width, doc.height, Default::default()));
            ui.close();
        }
        ui.menu_button("Rotate and flip", |ui| {
            use Transform::*;
            for (op, label) in [
                (Clockwise, "Rotate 90° clockwise"),
                (Counterclockwise, "Rotate 90° counterclockwise"),
                (HalfTurn, "Rotate 180°"),
                (Horizontal, "Flip horizontally"),
                (Vertical, "Flip vertically"),
            ] {
                if ui.button(label).clicked() {
                    self.request(Apply(op), ui.ctx());
                    ui.close();
                }
            }
        });
    }

    pub(super) fn crop_button(&mut self, ui: &mut Ui) {
        if ui
            .add_enabled(self.enabled(Crop), egui::Button::new("Crop to selection"))
            .clicked()
        {
            self.request(Crop, ui.ctx());
            ui.close();
        }
    }

    pub(super) fn shortcuts(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            if self.dialog.is_none() && !self.text.active() && !self.painting.document.modified() {
                self.clear_recovery();
                return;
            }
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.dialog.is_none() {
                self.request(Exit, ctx);
            }
            return;
        }
        if self.canvas_drag.is_some() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.canvas_drag = None;
            }
            return;
        }
        if self.dialog.is_none() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
            self.dialog = Some(Dialog::Keys);
            return;
        }
        if self.dialog.is_none() && self.text.active() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.finish_text(false);
                return;
            }
            if ctx.input_mut(|i| i.consume_shortcut(&shortcut(Key::Enter, false))) {
                self.finish_text(true);
                return;
            }
            for (cmd, _, key, shift) in FILE.into_iter().rev() {
                if ctx.input_mut(|i| i.consume_shortcut(&shortcut(key, shift))) {
                    self.request(cmd, ctx);
                    return;
                }
            }
            return;
        }
        if self.dialog.is_some() || ctx.wants_keyboard_input() {
            return;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&shortcut(Key::R, false))) {
            self.request(ResizeImage, ctx);
            return;
        }
        if ctx.input(|i| i.modifiers.is_none()) {
            for (tool, _) in super::TOOLS {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, tool.key())) {
                    self.painting.finish();
                    self.painting.document.commit_paste();
                    self.tool = tool;
                    return;
                }
            }
            if ctx.input(|i| i.key_pressed(Key::Num0)) {
                self.zoom = Zoom::Fit;
            }
            if ctx.input(|i| i.key_pressed(Key::Num1)) {
                self.zoom = Zoom::Percent(100);
            }
            if ctx.input(|i| i.key_pressed(Key::X)) {
                std::mem::swap(&mut self.foreground, &mut self.background);
            }
        }
        // egui-winit translates Ctrl/Cmd+C and X into events, and swallows
        // the V press for non-text clipboards. Its key release still arrives.
        let native = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Cut => Some(Cut),
                egui::Event::Copy => Some(CopyImage),
                egui::Event::Key {
                    key: Key::V,
                    pressed: false,
                    modifiers,
                    ..
                } if modifiers.command => Some(if modifiers.shift { PasteLayer } else { Paste }),
                _ => None,
            })
        });
        if let Some(cmd) = native {
            if self.enabled(cmd) {
                self.request(cmd, ctx);
            }
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if !self.painting.cancel_drag() && !self.painting.is_drawing() {
                self.painting.document.commit_paste();
                self.painting.document.selection = None;
            }
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Backspace)) && self.enabled(Delete) {
            self.request(Delete, ctx);
            return;
        }
        // Consume the more specific shifted combinations first.
        for (cmd, _, key, shift) in [(Redo, "", Key::Z, true)]
            .into_iter()
            .chain(FILE.into_iter().rev())
            .chain(EDIT)
        {
            if ctx.input_mut(|i| i.consume_shortcut(&shortcut(key, shift))) {
                if self.enabled(cmd) {
                    self.request(cmd, ctx);
                }
                break;
            }
        }
    }

    fn request(&mut self, cmd: Command, ctx: &Context) {
        self.finish_text(true);
        self.painting.finish();
        if !matches!(
            cmd,
            Undo | Redo | CopyImage | Cut | Delete | Paste | PasteLayer | OpenLayer | Crop
        ) {
            let doc = &mut self.painting.document;
            if matches!(cmd, Invert) {
                doc.commit_paste_keep_selection();
            } else {
                doc.commit_paste();
            }
        }
        if matches!(cmd, New | Open | Exit) && self.painting.document.history.modified() {
            self.dialog = Some(Dialog::Changes(cmd));
        } else {
            self.execute(cmd, ctx);
        }
    }

    fn replace(&mut self, doc: Document, path: Option<PathBuf>) {
        self.clear_recovery();
        self.painting = Painting::new(doc);
        self.path = path;
        self.zoom = Zoom::Fit;
        self.zoom_anchor = None;
    }

    fn execute(&mut self, cmd: Command, ctx: &Context) {
        match cmd {
            ResizeImage => {
                let doc = &self.painting.document;
                self.dialog = Some(Dialog::Resize {
                    width: doc.width as u32,
                    height: doc.height as u32,
                    locked: true,
                    smooth: self.preferences.smooth,
                });
            }
            Apply(op) => {
                if let Err(e) = self
                    .painting
                    .document
                    .transform(op, ctx.input(|i| i.max_texture_side))
                {
                    self.dialog = Some(Dialog::Error(e.to_string()));
                } else {
                    self.zoom = Zoom::Fit;
                    self.zoom_anchor = None;
                }
            }
            Undo | Redo => {
                let before = self.painting.dimensions();
                self.painting.document.step(cmd == Redo);
                if before != self.painting.dimensions() {
                    self.zoom = Zoom::Fit;
                }
            }
            SelectAll => {
                self.painting.document.selection = Some(self.painting.document.all());
                self.tool = super::Tool::Select;
            }
            Deselect => self.painting.document.selection = None,
            Invert => {
                let doc = &mut self.painting.document;
                doc.selection = doc
                    .selection
                    .as_ref()
                    .and_then(|s| s.invert(doc.width, doc.height));
            }
            Crop => {
                self.painting.document.crop();
                self.zoom = Zoom::Fit;
            }
            Delete => self.painting.document.clear_selection(),
            Cut | CopyImage => {
                match self
                    .clipboard
                    .write(self.painting.document.copy_selection())
                {
                    Ok(()) if cmd == Cut => self.painting.document.clear_selection(),
                    Ok(()) => {}
                    Err(err) => {
                        self.dialog = Some(Dialog::Error(format!(
                            "Could not copy the image. The layer is unchanged.\n{err}"
                        )))
                    }
                }
            }
            Paste | PasteLayer => {
                let limit = ctx.input(|i| i.max_texture_side);
                match self.clipboard.read(limit).and_then(|patch| {
                    self.painting.document.paste(
                        patch,
                        (cmd == PasteLayer).then(|| "Pasted".into()),
                        limit,
                    )
                }) {
                    Ok(()) => self.tool = super::Tool::Select,
                    Err(err) => {
                        self.dialog = Some(Dialog::Error(format!(
                            "Could not paste the clipboard image.\n{err}"
                        )))
                    }
                }
            }
            New => self.dialog = Some(Dialog::Dimensions(self.new_size.0, self.new_size.1)),
            Open | OpenLayer => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        "Images and projects",
                        &["rens", "png", "jpg", "jpeg", "gif", "tif", "tiff"],
                    )
                    .pick_file()
                {
                    let layer_name = (cmd == OpenLayer).then(|| {
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .chars()
                            .take(128)
                            .collect::<String>()
                    });
                    match files::open(&path, ctx.input(|i| i.max_texture_side)) {
                        Ok(opened) if opened.multiple => {
                            self.dialog =
                                Some(Dialog::FirstImage(Box::new(opened.document), layer_name))
                        }
                        Ok(opened) => {
                            if let Some(name) = layer_name {
                                self.insert_image(opened.document, name, ctx);
                            } else {
                                self.replace(opened.document, Some(path))
                            }
                        }
                        Err(err) => {
                            self.dialog = Some(Dialog::Error(format!(
                                "Could not open {}.\n{err}",
                                path.display()
                            )))
                        }
                    }
                }
            }
            Save | SaveAs | Export => self.choose_save(cmd, None, ctx),
            Exit => {
                self.clear_recovery();
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        ctx.request_repaint();
    }

    fn insert_image(&mut self, mut image: Document, name: String, ctx: &Context) {
        let pixels =
            if image.layers.len() == 1 && image.layers[0].visible && image.layers[0].opacity == 100
            {
                std::mem::take(&mut image.layers[0].pixels)
            } else {
                image.flattened()
            };
        let patch = crate::document::selection::Patch {
            width: image.width,
            height: image.height,
            pixels,
        };
        let limit = ctx.input(|i| i.max_texture_side);
        match self.painting.document.paste(patch, Some(name), limit) {
            Ok(()) => {
                self.zoom = Zoom::Fit;
                self.tool = super::Tool::Select;
            }
            Err(e) => self.dialog = Some(Dialog::Error(format!("Could not open as layer.\n{e}"))),
        }
    }

    fn choose_save(&mut self, cmd: Command, after: Option<Command>, ctx: &Context) {
        let layered = self.painting.document.needs_project();
        if cmd == Save
            && let Some(path) = self.path.clone()
            && (!layered || is_project(&path))
        {
            self.write(path, false, after, ctx);
            return;
        }
        let name = self
            .path
            .as_deref()
            .and_then(|p| p.file_stem())
            .unwrap_or("Untitled".as_ref())
            .to_string_lossy();
        let export = cmd == Export;
        let project = !export && (layered || self.path.as_deref().is_some_and(is_project));
        let (title, filter, extensions, suggested) = if project {
            (
                "Save Rensance project",
                "Rensance project",
                &["rens"][..],
                format!("{name}.rens"),
            )
        } else if export {
            (
                "Export copy — choose extension",
                "PNG, JPEG, GIF or TIFF",
                files::EXTENSIONS,
                format!("{name}-copy.png"),
            )
        } else {
            (
                "Save As — choose extension",
                "Images and projects",
                &["png", "jpg", "jpeg", "gif", "tif", "tiff", "rens"][..],
                format!("{name}.png"),
            )
        };
        let Some(mut path) = rfd::FileDialog::new()
            .set_title(title)
            .add_filter(filter, extensions)
            .set_file_name(suggested)
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension(if project { "rens" } else { "png" });
            if path.exists() {
                self.dialog = Some(Dialog::Overwrite(path, export, after));
                return;
            }
        }
        self.write(path, export, after, ctx);
    }

    fn write(&mut self, path: PathBuf, export: bool, after: Option<Command>, ctx: &Context) {
        if self
            .data_dir
            .as_ref()
            .is_some_and(|dir| crate::session::reserved(dir, &path))
        {
            self.dialog = Some(Dialog::Error(
                "This filename is reserved for recovery copies. Choose another name or folder."
                    .into(),
            ));
            return;
        }
        if !export && self.painting.document.needs_project() && !is_project(&path) {
            self.dialog = Some(Dialog::Error(
                "Save as .rens to keep your layers. Use Export copy for a flat image.".into(),
            ));
            return;
        }
        if export && is_project(&path) {
            self.dialog = Some(Dialog::Error(
                "Choose a PNG, JPEG, GIF or TIFF image for export.".into(),
            ));
            return;
        }
        if export
            && self.path.as_ref().is_some_and(|current| {
                current == &path
                    || current
                        .canonicalize()
                        .is_ok_and(|p| path.canonicalize().is_ok_and(|dest| dest == p))
            })
        {
            self.dialog = Some(Dialog::Error(
                "Choose a different file for the exported copy.".into(),
            ));
            return;
        }
        match files::save(&path, &self.painting.document) {
            Ok(()) => {
                if !export {
                    self.path = Some(path);
                    self.painting.document.history.mark_saved();
                    self.clear_recovery();
                }
                if let Some(cmd) = after {
                    self.execute(cmd, ctx);
                }
            }
            Err(err) => {
                self.dialog = Some(Dialog::Error(format!(
                    "Could not save {}.\n{err}",
                    path.display()
                )))
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn show_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let limit = ctx.input(|i| i.max_texture_side);
        let modal = egui::Modal::new("document dialog".into())
            .show(ctx, |ui| dialog.show(ui, limit, &self.painting.document));
        use Choice::*;
        match (modal.inner, dialog) {
            (Pending, d) if !modal.should_close() => self.dialog = Some(d),
            (Accept, Dialog::Recover) => self.recover(limit),
            (Discard, Dialog::Recover) => self.clear_recovery(),
            (_, Dialog::Recover) => self.defer_recovery(),
            (Accept, Dialog::Preferences(p)) => self.save_preferences(ctx, p),
            (
                Accept,
                Dialog::Resize {
                    width,
                    height,
                    smooth,
                    ..
                },
            ) => self.execute(Apply(Transform::Resize(width, height, smooth)), ctx),
            (Accept, Dialog::Rename(name)) => self.painting.document.rename(&name),
            (Accept, Dialog::Flatten) => self
                .painting
                .document
                .action(crate::document::layers::Action::Flatten),
            (Accept, Dialog::Changes(cmd)) => self.choose_save(Save, Some(cmd), ctx),
            (Discard, Dialog::Changes(cmd)) => self.execute(cmd, ctx),
            (Accept, Dialog::Canvas(w, h, edges)) => self.resize_canvas(w, h, edges, ctx),
            (Accept, Dialog::Extend(m)) => {
                if let Err(err) = self.painting.document.extend_canvas(m, limit) {
                    self.dialog = Some(Dialog::Error(err.to_string()));
                } else {
                    self.zoom = Zoom::Fit;
                    self.zoom_anchor = None;
                }
            }
            (Accept, Dialog::Dimensions(w, h)) => {
                self.new_size = (w, h);
                self.replace(Document::blank(w as usize, h as usize), None);
            }
            (Accept, Dialog::FirstImage(doc, None)) => self.replace(*doc, None),
            (Accept, Dialog::FirstImage(doc, Some(name))) => self.insert_image(*doc, name, ctx),
            (Accept, Dialog::Overwrite(path, export, after)) => {
                self.write(path, export, after, ctx)
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
enum Choice {
    Pending,
    Accept,
    Discard,
    Cancel,
}

impl Dialog {
    fn show(&mut self, ui: &mut Ui, limit: usize, doc: &Document) -> Choice {
        use Choice::*;
        ui.set_max_width(400.);
        let mut enabled = true;
        let action = match self {
            Self::Keys => {
                ui.heading("Keyboard shortcuts");
                egui::Grid::new("tool keys")
                    .striped(true)
                    .spacing([14., 4.])
                    .show(ui, |ui| {
                        for pair in super::TOOLS.as_chunks::<2>().0 {
                            for (tool, label) in pair {
                                ui.strong(tool.key().name());
                                ui.label(*label);
                            }
                            ui.end_row();
                        }
                    });
                ui.separator();
                ui.label("X   Swap colors      0   Fit to window      1   100%");
                ui.label(format!(
                    "{}   Resize image",
                    ui.ctx().format_shortcut(&shortcut(Key::R, false))
                ));
                ui.label(format!(
                    "{}   Apply text",
                    ui.ctx().format_shortcut(&shortcut(Key::Enter, false))
                ));
                ui.label("Esc   Cancel preview or clear selection");
                ui.small("See File and Edit for document shortcuts.");
                return if ui.button("Close").clicked() {
                    Cancel
                } else {
                    Pending
                };
            }
            Self::Recover => {
                ui.heading("Restore unsaved work?");
                ui.label("An earlier session left a layered recovery copy. Restore opens it as an untitled image. Cancel keeps it for later.");
                "Restore"
            }
            Self::Preferences(p) => {
                super::desktop::preferences(ui, p);
                "Apply"
            }
            Self::Resize {
                width,
                height,
                locked,
                smooth,
            } => {
                ui.heading("Resize image");
                ui.label(format!("Current size   {} × {} px", doc.width, doc.height));
                let scale =
                    |n: u32, a: usize, b: usize| ((n as usize * a + b / 2) / b).max(1) as u32;
                ui.horizontal(|ui| {
                    ui.label("Width");
                    if ui
                        .add(
                            egui::DragValue::new(width)
                                .range(1..=8192)
                                .clamp_existing_to_range(false)
                                .suffix(" px"),
                        )
                        .changed()
                        && *locked
                    {
                        *height = scale(*width, doc.height, doc.width);
                    }
                    ui.label("Height");
                    if ui
                        .add(
                            egui::DragValue::new(height)
                                .range(1..=8192)
                                .clamp_existing_to_range(false)
                                .suffix(" px"),
                        )
                        .changed()
                        && *locked
                    {
                        *width = scale(*height, doc.width, doc.height);
                    }
                });
                if ui.checkbox(locked, "Keep aspect ratio").changed() && *locked {
                    *height = scale(*width, doc.height, doc.width);
                }
                super::desktop::sampling(ui, smooth);
                ui.small("Resizes all layers and clears the selection.");
                enabled = (*width as usize, *height as usize) != (doc.width, doc.height);
                if let Err(e) = doc.check_size(*width, *height, limit) {
                    enabled = false;
                    ui.label(e.to_string());
                }
                "Resize"
            }
            Self::Rename(name) => {
                ui.heading("Rename layer");
                let r = ui.add(egui::TextEdit::singleline(name).char_limit(128));
                enabled = !name.trim().is_empty();
                if enabled && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    return Accept;
                }
                "Rename"
            }
            Self::Flatten => {
                ui.heading("Flatten image?");
                ui.label(
                    "This combines visible layers and removes hidden layers. You can undo it.",
                );
                "Flatten"
            }
            Self::Changes(_) => {
                ui.heading("Save changes before continuing?");
                ui.label("Discarding will lose your unsaved edits.");
                "Save"
            }
            Self::Canvas(w, h, edges) => {
                ui.heading("Canvas size");
                ui.label("Choose which edges to extend with transparency or crop.");
                ui.horizontal(|ui| {
                    ui.label("Width");
                    ui.add(egui::DragValue::new(w).range(1..=8192).suffix(" px"));
                    ui.label("Height");
                    ui.add(egui::DragValue::new(h).range(1..=8192).suffix(" px"));
                });
                ui.horizontal(|ui| {
                    ui.label("Change width on");
                    ui.selectable_value(&mut edges.left, true, "Left");
                    ui.selectable_value(&mut edges.left, false, "Right");
                });
                ui.horizontal(|ui| {
                    ui.label("Change height on");
                    ui.selectable_value(&mut edges.top, true, "Top");
                    ui.selectable_value(&mut edges.top, false, "Bottom");
                });
                enabled = (*w, *h) != (doc.width, doc.height);
                if let Err(e) = doc.check_size(*w as u32, *h as u32, limit) {
                    enabled = false;
                    ui.label(e.to_string());
                } else if *w < doc.width || *h < doc.height {
                    ui.label("This will crop pixels on all layers. You can undo it.");
                }
                "Apply"
            }
            Self::Extend(m) => {
                ui.heading("Extend canvas");
                ui.label("Add white space without scaling the image.");
                egui::Grid::new("margins").show(ui, |ui| {
                    for (name, value) in [
                        ("Top", &mut m.top),
                        ("Bottom", &mut m.bottom),
                        ("Left", &mut m.left),
                        ("Right", &mut m.right),
                    ] {
                        ui.label(name);
                        ui.add(egui::DragValue::new(value).range(0..=8192).suffix(" px"));
                        ui.end_row();
                    }
                });
                match doc.expanded_size(*m, limit) {
                    Ok((w, h)) => {
                        enabled = *m != Default::default();
                        ui.label(format!("{} × {} to {w} × {h} px", doc.width, doc.height));
                    }
                    Err(err) => {
                        enabled = false;
                        ui.label(err.to_string());
                    }
                }
                "Extend"
            }
            Self::Dimensions(w, h) => {
                ui.heading("New image");
                ui.horizontal(|ui| {
                    ui.label("Width");
                    ui.add(egui::DragValue::new(w).range(1..=8192).suffix(" px"));
                    ui.label("Height");
                    ui.add(egui::DragValue::new(h).range(1..=8192).suffix(" px"));
                });
                if let Err(err) = files::validate(*w, *h, limit) {
                    enabled = false;
                    ui.label(err.to_string());
                }
                "Create"
            }
            Self::FirstImage(_, name) => {
                ui.heading("Open only the first image?");
                ui.label(if name.is_some(){"Only the first frame or page will be added as a layer."}else{"This file has multiple frames or pages. Only the first will open as an untitled image."});
                "Open first image"
            }
            Self::Overwrite(path, ..) => {
                ui.heading("Replace existing file?");
                ui.label(path.display().to_string());
                "Replace"
            }
            Self::Error(err) => {
                ui.heading("Rensance");
                ui.label(err.as_str());
                return if ui.button("OK").clicked() {
                    Cancel
                } else {
                    Pending
                };
            }
        };
        ui.horizontal(|ui| {
            if ui.add_enabled(enabled, egui::Button::new(action)).clicked() {
                Accept
            } else if matches!(self, Self::Changes(_) | Self::Recover)
                && ui.button("Discard").clicked()
            {
                Discard
            } else if ui.button("Cancel").clicked() {
                Cancel
            } else {
                Pending
            }
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layered_saves_protect_the_source_and_export_keeps_the_project_active() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("photo.png");
        let project = dir.path().join("working.rens");
        let export = dir.path().join("annotation.png");
        app.replace(Document::blank(2, 2), None);
        app.write(source.clone(), false, None, &ctx);
        app.painting
            .document
            .action(crate::document::layers::Action::Add);
        app.painting
            .document
            .line((0, 0), (1, 1), 1, [255, 0, 0, 255]);
        app.write(source.clone(), false, Some(Exit), &ctx);
        assert!(matches!(app.dialog.take(), Some(Dialog::Error(_))));
        assert!(!app.closing);
        assert_eq!(
            files::open(&source, 8192).unwrap().document.pixels()[0],
            [0; 4]
        );
        app.write(project.clone(), false, None, &ctx);
        assert!(!app.painting.document.history.modified());
        app.painting.document.rename("Circle");
        app.write(export.clone(), true, None, &ctx);
        assert!(app.painting.document.history.modified());
        assert_eq!(app.path.as_ref(), Some(&project));
        assert_eq!(
            files::open(&export, 8192).unwrap().document.pixels()[0],
            [255, 0, 0, 255]
        );
        app.request(Save, &ctx);
        assert_eq!(
            files::open(&project, 8192).unwrap().document.layer_name(),
            "Circle"
        );
    }

    #[test]
    fn failed_save_never_continues_to_exit_and_export_keeps_save_point() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.replace(Document::blank(4, 4), None);
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("sample.png");
        app.write(original.clone(), false, None, &ctx);
        app.painting
            .document
            .line((0, 0), (3, 3), 1, [0, 0, 0, 255]);
        for cmd in [New, Open, Exit] {
            app.request(cmd, &ctx);
            assert!(matches!(app.dialog.take(),Some(Dialog::Changes(c)) if c==cmd));
        }
        app.write(
            dir.path().join("missing").join("file.png"),
            false,
            Some(Exit),
            &ctx,
        );
        assert!(matches!(app.dialog.take(), Some(Dialog::Error(_))));
        assert!(!app.closing);
        let copy = dir.path().join("copy.png");
        app.write(copy.clone(), true, None, &ctx);
        assert_eq!(app.path.as_ref(), Some(&original));
        assert!(app.painting.document.history.modified());
        assert_eq!(
            files::open(&copy, 8192).unwrap().document.pixels()[0],
            [0, 0, 0, 255]
        );
        assert_eq!(
            files::open(&original, 8192).unwrap().document.pixels()[0],
            [0; 4]
        );
        app.request(Save, &ctx);
        assert!(!app.painting.document.history.modified());
        assert_eq!(
            files::open(&original, 8192).unwrap().document.pixels()[0],
            [0, 0, 0, 255]
        );
    }
}

#[cfg(test)]
mod release_tests {
    use super::*;
    use crate::document::tools::{Figure, Shape};
    use crate::icons::Tool;

    #[test]
    fn keys_respect_dialogs_and_command_modifiers() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        let press = |app: &mut Rensance, key, modifiers| {
            let _ = ctx.run(
                egui::RawInput {
                    modifiers,
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ctx| app.shortcuts(ctx),
            );
        };
        press(&mut app, Key::R, Modifiers::COMMAND);
        assert!(matches!(app.dialog, Some(Dialog::Resize { .. })));
        press(&mut app, Key::B, Modifiers::NONE);
        assert_eq!(app.tool, Tool::Pencil);
        app.dialog = None;
        press(&mut app, Key::B, Modifiers::NONE);
        assert_eq!(app.tool, Tool::Brush);
        press(&mut app, Key::X, Modifiers::NONE);
        assert_eq!(app.foreground, egui::Color32::WHITE);
    }

    #[test]
    #[ignore = "writes the system clipboard, run only on an isolated display"]
    fn native_clipboard_paste_preserves_zoom() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.replace(Document::blank(4, 4), None);
        app.zoom = Zoom::Percent(50);
        app.request(CopyImage, &ctx);
        app.request(Paste, &ctx);
        assert!(app.painting.document.has_paste());
        assert!(app.zoom == Zoom::Percent(50));
        app.request(PasteLayer, &ctx);
        assert_eq!(app.painting.document.layers.len(), 2);
        assert!(app.zoom == Zoom::Percent(50));
    }

    #[test]
    fn annotate_jpeg_and_export_lossless_copy() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("photo.jpg");
        let dst = dir.path().join("marked.png");
        files::save(
            &src,
            &Document::from_pixels(80, 60, vec![[40, 120, 200, 255]; 4800]),
        )
        .unwrap();
        let original = std::fs::read(&src).unwrap();
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.replace(files::open(&src, 8192).unwrap().document, Some(src.clone()));
        let doc = &mut app.painting.document;
        let center = doc.sample((30, 30));
        let red = [255, 0, 0, 255];
        doc.figure(Figure {
            kind: Shape::Ellipse,
            start: (10, 10),
            end: (50, 50),
            width: 3,
            filled: false,
            color: red,
        });
        doc.history.finish();
        app.write(dst.clone(), true, None, &ctx);
        let copy = files::open(&dst, 8192).unwrap().document;
        assert_eq!(copy.sample((30, 10)), red);
        assert_eq!(copy.sample((30, 30)), center);
        assert_eq!(std::fs::read(&src).unwrap(), original);
        assert_eq!(app.path, Some(src));
    }

    #[test]
    fn open_as_layer_preserves_document_and_uses_file_name() {
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        let path = PathBuf::from("drawing.rens");
        app.replace(Document::blank(3, 3), Some(path.clone()));
        app.insert_image(
            Document::from_pixels(1, 1, vec![[255; 4]]),
            "picture.png".into(),
            &ctx,
        );
        assert_eq!(app.path, Some(path));
        let doc = &mut app.painting.document;
        assert_eq!(doc.active, 1);
        assert_eq!(doc.layer_name(), "picture.png");
        assert_eq!(doc.sample((1, 1)), [255; 4]);
        assert_eq!(doc.layers[0].pixels, [[0; 4]; 9]);
        doc.step(false);
        assert_eq!(doc.layers.len(), 1);
        assert!(!doc.modified());
    }
}
