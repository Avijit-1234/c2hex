#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod compiler;
mod config;
mod toolchain;

use app::C2HexApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([560.0, 440.0])
            .with_min_inner_size([480.0, 380.0]),
        ..Default::default()
    };

    eframe::run_native(
        "C2Hex — 8051 C to HEX",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            Ok(Box::new(C2HexApp::default()))
        }),
    )
}
