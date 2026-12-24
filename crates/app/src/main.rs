//! AnvilWrite — Ultra hafif, yüksek performanslı yerel Rust kelime işlemci giriş noktası.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod editor;
mod fonts;
mod icons;
mod modals;
mod ribbon;
mod settings;
mod theme;
mod updater;
mod versions;
mod win_drop;

use std::path::PathBuf;
use std::sync::Arc;

use app::AnvilWriteApp;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/anvilwrite_icon.png");

fn load_window_icon() -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    }))
}

fn main() -> eframe::Result<()> {
    win_drop::init_app_user_model_id();
    let mut startup_file: Option<PathBuf> = None;
    let mut startup_template: Option<String> = None;
    for arg in std::env::args_os().skip(1) {
        if let Some(s) = arg.to_str() {
            if let Some(slug) = s.strip_prefix("--template=") {
                startup_template = Some(slug.to_string());
                continue;
            }
        }
        if startup_file.is_none() {
            startup_file = Some(PathBuf::from(arg));
        }
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AnvilWrite — Yüksek Performanslı Kelime İşlemci")
        .with_decorations(false)
        .with_inner_size([1360.0, 840.0])
        .with_min_inner_size([860.0, 520.0])
        .with_drag_and_drop(true);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };

    eframe::run_native(
        "AnvilWrite",
        options,
        Box::new(move |cc| {
            let mut app = AnvilWriteApp::new(&cc.egui_ctx, startup_file);
            if let Some(ref slug) = startup_template {
                app.apply_cli_template(slug);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests;
