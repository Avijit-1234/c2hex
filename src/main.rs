#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod compiler;
mod config;
mod toolchain;

use app::C2HexApp;
use config::AppConfig;
use eframe::egui::{self, FontFamily, FontId, TextStyle, Theme};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([600.0, 450.0])
            .with_min_inner_size([520.0, 390.0]),
        ..Default::default()
    };

    eframe::run_native(
        "C2Hex - 8051 C to HEX",
        options,
        Box::new(|cc| {
            let cfg = AppConfig::load();
            if cfg.dark_mode {
                cc.egui_ctx.set_visuals(egui::Visuals::dark());
            } else {
                cc.egui_ctx.set_visuals(egui::Visuals::light());
            }

            for theme in [Theme::Light, Theme::Dark] {
                cc.egui_ctx.style_mut_of(theme, |style| {
                    style.text_styles.insert(
                        TextStyle::Heading,
                        FontId::new(18.0, FontFamily::Proportional),
                    );
                    style.text_styles.insert(
                        TextStyle::Body,
                        FontId::new(13.5, FontFamily::Proportional),
                    );
                    style.text_styles.insert(
                        TextStyle::Button,
                        FontId::new(13.0, FontFamily::Proportional),
                    );
                    style.text_styles.insert(
                        TextStyle::Monospace,
                        FontId::new(12.5, FontFamily::Monospace),
                    );
                    style.text_styles.insert(
                        TextStyle::Small,
                        FontId::new(12.5, FontFamily::Proportional),
                    );
                });
            }

            Ok(Box::new(C2HexApp::from_config(cfg)))
        }),
    )
}