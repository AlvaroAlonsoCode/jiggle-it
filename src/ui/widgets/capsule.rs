use eframe::egui;

use crate::platform::glass::{Glass, GlassLook};
use crate::ui::theme::{ACCENT, overlay};

/// Under the selected value of a wheel, and the size of a button in a card.
pub const CAPSULE_HEIGHT: f32 = 28.0;

/// A capsule of glass that lights up under the pointer. The caller paints what's on it.
pub fn glass_capsule(ui: &egui::Ui, id: egui::Id, response: &egui::Response, rect: egui::Rect, tinted: bool) {
    let radius = rect.height() / 2.0;
    if Glass::available() {
        let look = GlassLook { tint: tinted.then_some(ACCENT), enabled: ui.is_enabled() };
        // The window picks this up once egui has laid everything out.
        ui.data_mut(|d| d.insert_temp(id, look));
        // Not cleared, or the card would lose its fill in the corners around the capsule.
        egui::EmbeddedView::new(id).clear(false).show_in(ui, rect);
        // macOS drops the tint in background windows, which would leave white text on pale grey.
        if tinted && !ui.input(|i| i.viewport().focused.unwrap_or(false)) {
            ui.painter().rect_filled(rect, radius, ACCENT);
        }
    } else {
        let fill = if tinted { ACCENT } else { overlay(ui.visuals(), 24) };
        ui.painter().rect_filled(rect, radius, fill);
    }
    let light = if response.is_pointer_button_down_on() {
        34
    } else if response.hovered() {
        16
    } else {
        0
    };
    ui.painter().rect_filled(rect, radius, egui::Color32::from_white_alpha(light));
    if response.has_focus() {
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
    }
}
