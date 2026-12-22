#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod canvas;
mod caption;
mod document;
mod files;
mod history;
mod icons;
mod painting;
mod project;
mod session;

use eframe::egui;

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/generated/256.png"))
        .expect("decode the embedded Rensance icon");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("org.rensance.editor")
            .with_icon(icon)
            .with_inner_size([1100.0, 760.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Untitled - Rensance",
        options,
        Box::new(|cc| Ok(Box::new(app::Rensance::desktop(&cc.egui_ctx)))),
    )
}
