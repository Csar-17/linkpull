#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod windows;

use eframe::egui;

fn main() -> eframe::Result {
    let icon = egui::IconData {
        rgba: include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("LinkPull v", env!("CARGO_PKG_VERSION")))
            .with_inner_size([920.0, 690.0])
            .with_min_inner_size([740.0, 520.0])
            .with_icon(icon.clone()),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "LinkPull",
        options,
        Box::new(move |cc| {
            windows::set_icon(cc);
            Ok(Box::new(app::App::new(&cc.egui_ctx, icon)))
        }),
    )
}
