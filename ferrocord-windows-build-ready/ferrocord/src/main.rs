// The installer is a windowed program: stop Windows from opening a console behind it.
#![windows_subsystem = "windows"]

mod app;
mod theme;

use eframe::egui;

/// The window and taskbar icon, 64x64 raw RGBA. It is compiled into the program, so there is
/// no icon file to ship next to the .exe.
const ICON_RGBA: &[u8] = include_bytes!("../assets/icon-64.rgba");
const ICON_SIZE: u32 = 64;
const _: () = assert!(ICON_RGBA.len() == (ICON_SIZE * ICON_SIZE * 4) as usize);

const WINDOW_SIZE: [f32; 2] = [460.0, 680.0];

fn main() {
    // With no console, a crash would otherwise be silent.
    std::panic::set_hook(Box::new(|info| {
        fatal(&format!("FerroCord hit an unexpected error.\n\n{info}"));
    }));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(WINDOW_SIZE)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(egui::IconData {
                rgba: ICON_RGBA.to_vec(),
                width: ICON_SIZE,
                height: ICON_SIZE,
            }),
        centered: true,
        ..Default::default()
    };

    let result = eframe::run_native(
        "FerroCord",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(&cc.egui_ctx)))),
    );
    if let Err(err) = result {
        fatal(&format!(
            "FerroCord could not open its window.\n\n{err}\n\n\
             Updating your graphics driver usually fixes this."
        ));
    }
}

/// Reports a fatal problem in a message box; there is no console to print to.
#[cfg(windows)]
fn fatal(message: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("FerroCord")
        .set_description(message)
        .show();
}

#[cfg(not(windows))]
fn fatal(message: &str) {
    eprintln!("{message}");
}
