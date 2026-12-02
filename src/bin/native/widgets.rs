//! Reusable egui widgets matching GammaLocal's design language.

use eframe::egui;
use egui::{Color32, CornerRadius, Margin, RichText, Stroke};

pub fn pill(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    let frame = egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(10, 4));
    frame.show(ui, |ui| {
        ui.label(RichText::new(text).size(11.0).color(fg));
    });
}

pub fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(19.0).strong().color(Color32::from_rgb(238, 241, 250)));
}

pub fn muted(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(Color32::from_rgb(154, 163, 189)));
}

pub fn primary_button(ui: &mut egui::Ui, text: &str) -> bool {
    let btn = egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(Color32::from_rgb(109, 94, 242))
        .corner_radius(CornerRadius::same(10))
        .min_size(egui::vec2(0.0, 34.0));
    ui.add(btn).clicked()
}

pub fn secondary_button(ui: &mut egui::Ui, text: &str) -> bool {
    let btn = egui::Button::new(RichText::new(text).color(Color32::from_rgb(238, 241, 250)))
        .fill(Color32::from_rgb(28, 32, 48))
        .stroke(Stroke::new(1.0, Color32::from_rgb(50, 56, 80)))
        .corner_radius(CornerRadius::same(9));
    ui.add(btn).clicked()
}

pub fn ghost_button(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(text).color(Color32::from_rgb(154, 163, 189))).frame(false)).clicked()
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgb(28, 32, 48))
        .stroke(Stroke::new(1.0, Color32::from_rgb(45, 51, 75)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .shadow(egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(60),
        })
}

pub fn themed_card_frame(surface: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(surface)
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(18)))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(30))
        .shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(90),
        })
}

pub fn theme_swatch(ui: &mut egui::Ui, name: &str, a1: Color32, a2: Color32, active: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(58.0, 44.0), egui::Sense::click());
    let painter = ui.painter();
    let rounding = CornerRadius::same(10);
    painter.rect_filled(rect, rounding, a1);
    let half = egui::Rect::from_min_max(egui::pos2(rect.center().x, rect.min.y), rect.max);
    painter.rect_filled(half, rounding, a2);
    if active {
        painter.rect_stroke(
            rect.expand(2.0),
            rounding,
            Stroke::new(2.0, Color32::WHITE),
            egui::StrokeKind::Outside,
        );
    }
    let text_rect = egui::Rect::from_min_max(egui::pos2(rect.min.x, rect.max.y - 15.0), rect.max);
    painter.rect_filled(text_rect, CornerRadius::ZERO, Color32::from_black_alpha(140));
    painter.text(
        text_rect.center(),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(9.0),
        Color32::WHITE,
    );
    resp.clicked()
}

pub fn stat_box(ui: &mut egui::Ui, value: &str, label: &str, accent: Color32) {
    egui::Frame::new()
        .fill(accent.linear_multiply(0.12))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(value).size(24.0).strong().color(accent));
                ui.label(RichText::new(label).size(11.0).color(Color32::from_rgb(154, 163, 189)));
            });
        });
}

pub fn svg_preview(ui: &mut egui::Ui, rect: egui::Rect, seed: u64, a1: Color32, a2: Color32, a3: Color32) {
    let painter = ui.painter();
    let variant = seed % 4;
    let (cx1, cy1, cx2, cy2) = match variant {
        0 => (0.7, 0.3, 0.25, 0.7),
        1 => (0.3, 0.28, 0.75, 0.72),
        2 => (0.75, 0.7, 0.25, 0.3),
        _ => (0.5, 0.2, 0.5, 0.85),
    };
    let p1 = egui::pos2(rect.left() + rect.width() * cx1, rect.top() + rect.height() * cy1);
    let p2 = egui::pos2(rect.left() + rect.width() * cx2, rect.top() + rect.height() * cy2);
    painter.circle_filled(p1, rect.height() * 0.32, a1.linear_multiply(0.85));
    painter.circle_filled(p2, rect.height() * 0.24, a2.linear_multiply(0.8));
    let rect3 = egui::Rect::from_center_size(
        egui::pos2(rect.left() + rect.width() * 0.22, rect.top() + rect.height() * 0.62),
        egui::vec2(rect.width() * 0.3, rect.height() * 0.28),
    );
    painter.rect_filled(rect3, CornerRadius::same(40), a1.linear_multiply(0.4));
    let p4 = egui::pos2(rect.left() + rect.width() * 0.82, rect.top() + rect.height() * 0.2);
    painter.circle_filled(p4, rect.height() * 0.09, a3.linear_multiply(0.85));
}
