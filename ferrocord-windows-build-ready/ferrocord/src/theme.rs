//! Colors and styling: flat and dark, close to Discord's own client.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};

pub const BG: Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22);
pub const SURFACE: Color32 = Color32::from_rgb(0x2b, 0x2d, 0x31);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x35, 0x37, 0x3c);
pub const INSET: Color32 = Color32::from_rgb(0x11, 0x12, 0x14);
pub const BORDER: Color32 = Color32::from_rgb(0x3f, 0x41, 0x47);
pub const TEXT: Color32 = Color32::from_rgb(0xdb, 0xde, 0xe1);
pub const MUTED: Color32 = Color32::from_rgb(0x94, 0x9b, 0xa4);
pub const ACCENT: Color32 = Color32::from_rgb(0x58, 0x65, 0xf2);
pub const GREEN: Color32 = Color32::from_rgb(0x2d, 0xc7, 0x70);
pub const YELLOW: Color32 = Color32::from_rgb(0xf0, 0xb2, 0x32);
pub const RED: Color32 = Color32::from_rgb(0xf2, 0x3f, 0x43);

/// A stroke with an explicit `f32` width (a bare `1.0` makes the compiler guess the type).
pub fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.style_mut(|style| {
        style.visuals = visuals();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 8.0);

        let sizes = [
            (TextStyle::Heading, 22.0),
            (TextStyle::Body, 14.0),
            (TextStyle::Button, 14.0),
            (TextStyle::Small, 12.0),
        ];
        for (text_style, size) in sizes {
            style
                .text_styles
                .insert(text_style, FontId::proportional(size));
        }
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.5));
    });
}

fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.extreme_bg_color = INSET;
    v.faint_bg_color = SURFACE;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT;
    v.widgets.noninteractive.bg_stroke = stroke(1.0, BORDER);

    let radius = CornerRadius::same(6);
    v.widgets.inactive.corner_radius = radius;
    v.widgets.hovered.corner_radius = radius;
    v.widgets.active.corner_radius = radius;
    v.widgets.inactive.weak_bg_fill = SURFACE;
    v.widgets.inactive.bg_fill = SURFACE;
    v.widgets.hovered.weak_bg_fill = SURFACE_HOVER;
    v.widgets.hovered.bg_fill = SURFACE_HOVER;
    v.widgets.hovered.bg_stroke = stroke(1.0, BORDER);
    v
}

/// egui's bundled fonts, with Segoe UI in front when Windows has it, so the text looks native.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    if let Some(bytes) = system_font() {
        fonts
            .font_data
            .insert("system".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "system".to_owned());
        }
    }
    fonts
}

#[cfg(windows)]
fn system_font() -> Option<Vec<u8>> {
    let windir = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    std::fs::read(
        std::path::Path::new(&windir)
            .join("Fonts")
            .join("segoeui.ttf"),
    )
    .ok()
}

#[cfg(not(windows))]
fn system_font() -> Option<Vec<u8>> {
    None
}
