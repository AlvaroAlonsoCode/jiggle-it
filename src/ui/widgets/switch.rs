use eframe::egui;

use crate::ui::theme::{ACCENT, overlay};

/// A macOS switch. egui only has checkboxes.
pub fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(36.0, 18.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let (enabled, value) = (ui.is_enabled(), *on);
    response.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::Switch, enabled, value, label));

    let t = ui.ctx().animate_bool_responsive(response.id, *on);
    let track = overlay(ui.visuals(), 48).lerp_to_gamma(ACCENT, t);
    ui.painter().rect_filled(rect, rect.height() / 2.0, track);
    // The knob is a wide pill, as in macOS since 26.
    let knob = egui::vec2(21.0, 14.0);
    let x = egui::lerp(rect.left() + 2.0..=rect.right() - 2.0 - knob.x, t);
    let knob = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 2.0), knob);
    ui.painter().rect_filled(knob, knob.height() / 2.0, egui::Color32::WHITE);
    response
}
