use eframe::egui;

use crate::ui::theme::{CARD_RADIUS, GAP, MARGIN, WINDOW_WIDTH, overlay, semibold};

const TITLE_HEIGHT: f32 = 20.0;
const CONTROL_HEIGHT: f32 = 72.0;

/// One option: its name, something optional on the right of it, and the control underneath,
/// which gets the same rect in every card.
pub fn card(
    ui: &mut egui::Ui,
    title: &str,
    trailing: impl FnOnce(&mut egui::Ui),
    control: impl FnOnce(&mut egui::Ui, egui::Rect),
) {
    let width = (WINDOW_WIDTH - 2.0 * MARGIN - GAP) / 2.0;
    let height = GAP + TITLE_HEIGHT + 8.0 + CONTROL_HEIGHT + GAP;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let visuals = ui.visuals();
    let fill = if visuals.dark_mode { overlay(visuals, 14) } else { egui::Color32::from_white_alpha(130) };
    let stroke = egui::Stroke::new(0.5, overlay(visuals, 26));
    ui.painter().rect(rect, CARD_RADIUS, fill, stroke, egui::StrokeKind::Inside);

    let inner = rect.shrink(GAP);
    let (title_rect, _) = inner.split_top_bottom_at_y(inner.top() + TITLE_HEIGHT);
    let (_, control_rect) = inner.split_top_bottom_at_y(inner.bottom() - CONTROL_HEIGHT);
    let row = egui::UiBuilder::new().max_rect(title_rect);
    let mut title_ui = ui.new_child(row.layout(egui::Layout::left_to_right(egui::Align::Center)));
    title_ui.label(semibold(title, 13.0).color(title_ui.visuals().strong_text_color()));
    title_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), trailing);
    // In a child, so whatever the control allocates can't push the next card along.
    control(&mut ui.new_child(egui::UiBuilder::new().max_rect(control_rect)), control_rect);
}
