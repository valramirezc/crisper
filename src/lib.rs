pub mod domain;
pub mod engine;
pub mod input;
pub mod platform;
pub mod storage;
pub mod ui;

use dioxus_native::{Config, LogicalSize, WindowAttributes, launch_cfg};

/// Shared launcher invoked by desktop, iOS (`main.rs`), and Android (`android_main`).
pub fn run() {
    let attrs = WindowAttributes::default()
        .with_title("Crisper — Fridge Inventory & Waste Prevention")
        .with_surface_size(LogicalSize::new(480.0, 860.0))
        .with_min_surface_size(LogicalSize::new(360.0, 620.0));

    let config = Config::new().with_window_attributes(attrs);
    launch_cfg(ui::App, vec![], vec![Box::new(config)]);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: dioxus_native::AndroidApp) {
    dioxus_native::set_android_app(app);
    run();
}
