//! Theme bridge: GammaLocal's theme registry → egui visuals.

use eframe::egui;
use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Visuals};
use gammalocal_lib::themes::Theme;

fn hex(s: &str) -> Color32 {
    let h = s.trim_start_matches('#');
    let r = u8::from_str_radix(h.get(0..2).unwrap_or("00"), 16).unwrap_or(0);
    let g = u8::from_str_radix(h.get(2..4).unwrap_or("00"), 16).unwrap_or(0);
    let b = u8::from_str_radix(h.get(4..6).unwrap_or("00"), 16).unwrap_or(0);
    Color32::from_rgb(r, g, b)
}

pub fn color(s: &str) -> Color32 {
    hex(s)
}

/// Install the app-wide dark chrome (Gamma-style sidebar + editor canvas).
pub fn install(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = Color32::from_rgb(15, 17, 23);
    visuals.panel_fill = Color32::from_rgb(21, 24, 35);
    visuals.extreme_bg_color = Color32::from_rgb(28, 32, 48);
    visuals.faint_bg_color = Color32::from_rgb(28, 32, 48);
    visuals.selection.bg_fill = Color32::from_rgb(109, 94, 242);
    visuals.hyperlink_color = Color32::from_rgb(34, 184, 207);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(21, 24, 35);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(28, 32, 48);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(28, 32, 48);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(35, 40, 64);
    visuals.widgets.active.bg_fill = Color32::from_rgb(109, 94, 242);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(TextStyle::Heading, FontId::new(28.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Name("h2".into()), FontId::new(21.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Name("card-title".into()), FontId::new(26.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(13.0, FontFamily::Proportional));
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(238, 241, 250));
    ctx.set_style(style);
}

pub fn accent(theme: &Theme) -> Color32 {
    hex(theme.colors.accent1)
}
