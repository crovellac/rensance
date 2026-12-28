use super::{commands::Dialog, *};

impl Rensance {
    pub(super) fn resize_canvas(
        &mut self,
        w: usize,
        h: usize,
        edges: crate::document::margins::Edges,
        ctx: &Context,
    ) {
        let limit = ctx.input(|i| i.max_texture_side);
        self.painting.finish();
        self.finish_text(true);
        if let Err(err) = self.painting.document.size_canvas(w, h, edges, limit) {
            self.dialog = Some(Dialog::Error(err.to_string()));
        } else {
            self.zoom_anchor = None;
            ctx.request_repaint();
        }
    }

    pub(super) fn canvas_handle(&mut self, ui: &mut Ui, paper: Rect) {
        let handle = Rect::from_min_size(paper.max + vec2(2., 2.), vec2(11., 11.));
        let response = ui
            .interact(handle, ui.id().with("canvas grip"), Sense::drag())
            .on_hover_and_drag_cursor(egui::CursorIcon::ResizeNwSe)
            .on_hover_text("Drag to resize the canvas without scaling");
        ui.painter()
            .rect_filled(handle, 0., Color32::from_rgb(42, 105, 190));
        ui.painter().rect_stroke(
            handle,
            0.,
            Stroke::new(1_f32, Color32::WHITE),
            StrokeKind::Inside,
        );
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.canvas_drag = ui.input(|i| i.pointer.press_origin());
        }
        let Some(start) = self.canvas_drag else {
            return;
        };
        let Some(pos) = response.interact_pointer_pos() else {
            self.canvas_drag = None;
            return;
        };
        if !ui.input(|i| i.focused) || (!response.dragged() && !response.drag_stopped()) {
            self.canvas_drag = None;
            return;
        }
        // Keep the original zoom throughout the drag, even in Fit mode.
        let dimensions = self.painting.dimensions();
        let scale = paper.size() / dimensions;
        let next = (dimensions + (pos - start) / scale)
            .round()
            .clamp(vec2(1., 1.), vec2(8192., 8192.));
        let (w, h) = (next.x as usize, next.y as usize);
        let doc = &self.painting.document;
        let valid = doc
            .check_size(w as u32, h as u32, ui.input(|i| i.max_texture_side))
            .is_ok();
        let color = if valid {
            Color32::from_rgb(30, 120, 230)
        } else {
            Color32::RED
        };
        let outline = Rect::from_min_size(paper.min, next * scale);
        let painter = ui.painter();
        painter.rect_stroke(outline, 0., Stroke::new(2_f32, color), StrokeKind::Inside);
        let clip = ui.clip_rect();
        let label = Rect::from_min_size(
            (pos - vec2(146., 34.))
                .max(clip.min)
                .min((clip.max - vec2(140., 24.)).max(clip.min)),
            vec2(140., 24.),
        );
        painter.rect_filled(label, 0., Color32::from_gray(35));
        painter.text(
            label.center(),
            egui::Align2::CENTER_CENTER,
            format!("{w} × {h} px"),
            egui::FontId::proportional(14.),
            Color32::WHITE,
        );
        if response.drag_stopped() {
            self.canvas_drag = None;
            if next != dimensions {
                self.resize_canvas(w, h, Default::default(), ui.ctx());
            }
        }
    }
}
