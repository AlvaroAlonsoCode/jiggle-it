use std::time::Duration;

use eframe::egui;

use super::theme::{ACCENT, GAP, semibold};
use super::widgets::glass_capsule;
use crate::app::Jiggler;
use crate::platform::hotkey;

const HEIGHT: f32 = 60.0;

/// The state and the start/stop button in one: it says what's going on, and a click flips it.
pub fn toggle_button(ui: &mut egui::Ui, jiggler: &Jiggler, running: bool) {
    let title = if running { "Jiggling" } else { "Idle" };
    let hint = match (running, jiggler.remaining()) {
        (true, Some(left)) => format!("{} left · click to stop", format_duration(left)),
        (true, None) => "Click to stop".to_owned(),
        (false, _) => "Click to start".to_owned(),
    };

    let size = egui::vec2(ui.available_width(), HEIGHT);
    let response = ui.allocate_exact_size(size, egui::Sense::click()).1;
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("{title}. {hint}"))
    });
    let rect = response.rect;
    let radius = rect.height() / 2.0;
    let strong = if running { egui::Color32::WHITE } else { ui.visuals().strong_text_color() };
    let weak = strong.gamma_multiply(0.7);

    glass_capsule(ui, response.id.with("glass"), &response, rect, running);

    let center = egui::pos2(rect.left() + radius, rect.center().y);
    let disc_radius = radius - GAP;
    if running {
        // A slow pulse while the window is in front; a still halo otherwise, so a background
        // window doesn't redraw for hours.
        let focused = ui.input(|i| i.viewport().focused.unwrap_or(false));
        let t = if focused { (ui.input(|i| i.time) % 1.6 / 1.6) as f32 } else { 0.5 };
        ui.painter().circle_filled(center, disc_radius + 7.0 * t, egui::Color32::WHITE.gamma_multiply(0.3 * (1.0 - t)));
        ui.ctx().request_repaint_after(Duration::from_millis(if focused { 33 } else { 1000 }));
    }
    let (disc, glyph) = if running { (egui::Color32::WHITE, ACCENT) } else { (ACCENT, egui::Color32::WHITE) };
    ui.painter().circle_filled(center, disc_radius, disc);
    if running {
        ui.painter().rect_filled(egui::Rect::from_center_size(center, egui::vec2(13.0, 13.0)), 3.0, glyph);
    } else {
        let play = [(-4.5, -7.5), (8.0, 0.0), (-4.5, 7.5)].map(|(x, y)| center + egui::vec2(x, y));
        // The stroke rounds the corners a little, like the system symbol.
        ui.painter().add(egui::Shape::convex_polygon(play.to_vec(), glyph, egui::Stroke::new(1.5, glyph)));
    }

    let text = egui::Rect::from_min_max(
        egui::pos2(center.x + disc_radius + GAP, rect.center().y - 19.5),
        egui::pos2(rect.right() - 20.0, rect.center().y + 19.5),
    );
    let mut labels = ui.new_child(egui::UiBuilder::new().max_rect(text));
    labels.spacing_mut().item_spacing.y = 4.0;
    labels.add(egui::Label::new(semibold(title, 16.0).color(strong)).selectable(false));
    labels.add(egui::Label::new(egui::RichText::new(hint).size(12.0).color(weak)).selectable(false));
    ui.painter().text(
        text.right_center(),
        egui::Align2::RIGHT_CENTER,
        hotkey::LABEL,
        egui::FontId::proportional(13.0),
        weak,
    );

    if response.clicked() {
        jiggler.toggle();
    }
    if let Some(last) = jiggler.last_move().filter(|_| running) {
        response.on_hover_text(format!("Last move {} s ago", last.elapsed().as_secs()));
    }
}

fn format_duration(d: Duration) -> String {
    let secs = d.as_secs();
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_hours_only_when_there_are_any() {
        assert_eq!(format_duration(Duration::from_secs(59)), "00:59");
        assert_eq!(format_duration(Duration::from_secs(3599)), "59:59");
        assert_eq!(format_duration(Duration::from_secs(4499)), "1:14:59");
    }
}
