#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod hotkeys;
mod mad68;
mod profiles;
mod tray;
mod ui;

use eframe::egui;

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../icons/icon.png")).ok()?;
    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

use std::net::TcpListener;

fn main() -> eframe::Result<()> {
    // Lightweight cross-platform single-instance lock (kept alive for the lifetime of main)
    let Ok(_instance_lock) = TcpListener::bind("127.0.0.1:49681") else {
        return Ok(());
    };

    let start_hidden = std::env::args().any(|a| a == "--hidden");

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("MAD68 Driver (Rust Native)")
        .with_inner_size([1080.0, 660.0])
        .with_min_inner_size([960.0, 600.0])
        .with_visible(!start_hidden);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "MAD68 Driver",
        options,
        Box::new(move |cc| Ok(Box::new(ui::Mad68App::new(cc, start_hidden)))),
    )
}
