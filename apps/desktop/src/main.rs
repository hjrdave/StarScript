//! StarScript desktop editor.

// Release builds are GUI apps on Windows: no console window opens beside the editor.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

fn main() -> eframe::Result {
    // Opt-in measurement mode: no window, prints frame-time statistics and exits.
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if starscript_desktop::frame_time::requested(&args) {
        std::process::exit(starscript_desktop::frame_time::run(&args));
    }
    // With the profiling feature, time the stages of every frame for the overlay (F3).
    starscript_desktop::overlay::record();
    // A double-clicked Map file arrives as an argument on Windows and Linux. macOS sends an
    // open-documents event instead, which winit does not expose yet (see docs/packaging.md).
    let launch_file = starscript_desktop::launch_file(std::env::args_os().skip(1));
    let options = eframe::NativeOptions {
        viewport: starscript_desktop::window_chrome(
            egui::ViewportBuilder::default()
                .with_title("StarScript")
                .with_inner_size([1280.0, 800.0])
                .with_min_inner_size(starscript_desktop::theme::metrics::MIN_WINDOW),
        ),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: starscript_desktop::wgpu_options(),
        ..Default::default()
    };
    eframe::run_native(
        "StarScript",
        options,
        Box::new(move |cc| {
            let mut app = starscript_desktop::DesktopApp::new(cc);
            match launch_file {
                // A file that fails to open leaves Home showing with the error.
                Some(path) => {
                    app.open_path(&path);
                }
                // With no file, the tabs open at the last quit come back, over Home.
                None => app.restore_last_tabs(),
            }
            Ok(Box::new(app))
        }),
    )
}
