use std::time::Duration;

use eframe::egui;

use super::theme::{CARD_RADIUS, GAP, semibold};
use crate::platform::accessibility;

pub fn accessibility_banner(ui: &mut egui::Ui) {
    egui::Frame::new()
        .fill(ui.visuals().warn_fg_color.gamma_multiply(0.12))
        .corner_radius(CARD_RADIUS)
        .inner_margin(GAP)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semibold("Accessibility access needed", 13.0).color(ui.visuals().strong_text_color()));
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new("macOS blocks the pointer until you allow Jiggle It!")
                    .small()
                    .color(ui.visuals().strong_text_color().gamma_multiply(0.8)),
            );
            ui.add_space(8.0);
            if ui.button("Open Accessibility Settings").clicked() {
                accessibility::open_settings();
            }
        });
    // Pick up the permission as soon as it's granted.
    ui.ctx().request_repaint_after(Duration::from_secs(1));
}
