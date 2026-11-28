#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backup;
mod catalog;
mod driver_scanner;
mod i18n;
mod installer;
mod models;
mod runtimes;
mod tools;
mod ui;
mod utils;
mod vendor_catalog;

use eframe::egui;
use std::sync::Arc;

fn load_app_icon() -> egui::IconData {
    const ICON_RGBA: &[u8] = include_bytes!("../assets/icon_256.rgba");
    egui::IconData {
        rgba: ICON_RGBA.to_vec(),
        width: 256,
        height: 256,
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DriverUpdater 1.0")
            .with_icon(Arc::new(load_app_icon()))
            .with_decorations(false)
            .with_inner_size([980.0, 630.0])
            .with_min_inner_size([860.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "DriverUpdater",
        options,
        Box::new(|cc| Ok(Box::new(ui::DriverUpdaterApp::new(cc)))),
    )
}
