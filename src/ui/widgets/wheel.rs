use eframe::egui;

use super::{CAPSULE_HEIGHT, glass_capsule};
use crate::ui::theme::semibold;

/// The wheels are drums seen from the front, with this angle between values.
const RADIUS: f32 = 44.0;
const ANGLE: f32 = 0.6;
/// Where values have faded out, just short of the second one from the middle.
const HORIZON: f32 = 1.05;

/// A picker wheel. Scroll, drag, click a neighbour or use the arrow keys to turn it.
pub fn wheel(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    name: &str,
    value: &mut u32,
    options: &[u32],
    label: impl Fn(u32) -> String,
) -> egui::Response {
    use egui::accesskit::Action;

    let id = ui.scope_id().with(name);
    let mut response = ui.interact(rect, id, egui::Sense::click_and_drag());
    let last = options.len() - 1;
    let current = options.iter().position(|o| o == value).unwrap_or(0);
    let mut index = current;

    // The position in rows, fractional while the wheel turns, and when it was last pushed.
    let (mut pos, mut pushed) = ui.data(|d| d.get_temp::<(f32, f64)>(id)).unwrap_or((current as f32, 0.0));
    let (now, dt) = ui.input(|i| (i.time, i.stable_dt.min(0.1)));
    let scroll = if response.hovered() { ui.input(|i| i.smooth_scroll_delta().y) } else { 0.0 };
    let travel = response.drag_delta().y + scroll;
    if travel != 0.0 {
        pos = (pos - travel / (RADIUS * ANGLE)).clamp(0.0, last as f32);
        index = pos.round() as usize;
        pushed = now;
    }

    let mut step = 0;
    if let Some(p) = response.interact_pointer_pos().filter(|_| response.clicked()) {
        let height = ((p.y - rect.center().y) / RADIUS).clamp(-1.0, 1.0);
        step += (height.asin() / ANGLE).round() as i32;
    }
    if response.has_focus() {
        let arrows = egui::EventFilter { vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
        step += ui.input(|i| i.num_presses(egui::Key::ArrowDown) as i32 - i.num_presses(egui::Key::ArrowUp) as i32);
    }
    if ui.is_enabled() {
        step += ui.input(|i| {
            i.num_accesskit_action_requests(id, Action::Increment) as i32
                - i.num_accesskit_action_requests(id, Action::Decrement) as i32
        });
    }
    index = (index as i32 + step).clamp(0, last as i32) as usize;

    // Settle on a row once let go. The short wait lets slow scrolling add up instead of snapping back.
    if !response.dragged() && now - pushed > 0.12 {
        let left = index as f32 - pos;
        pos = if left.abs() < 0.01 { index as f32 } else { pos + left * (1.0 - (-18.0 * dt).exp()) };
    }
    if pos != index as f32 {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(id, (pos, pushed)));

    if index != current {
        *value = options[index];
        response.mark_changed();
    }
    let (enabled, number) = (ui.is_enabled(), *value as f64);
    response.widget_info(|| egui::WidgetInfo::slider(enabled, number, format!("{name}, {}", label(options[index]))));
    ui.ctx().accesskit_node_builder(id, |node| {
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
    });

    let capsule = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), CAPSULE_HEIGHT));
    glass_capsule(ui, id.with("glass"), &response, capsule, false);
    let color = ui.visuals().strong_text_color();
    let painter = ui.painter_at(rect);
    for (i, option) in options.iter().enumerate() {
        let angle = (i as f32 - pos) * ANGLE;
        if angle.abs() >= HORIZON {
            continue;
        }
        let mut galley = egui::WidgetText::from(semibold(label(*option), 17.0)).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        // Values shrink as they turn away, and flatten because they're seen at a slant.
        let size = 1.0 / (1.0 + 2.0 * (1.0 - angle.cos()));
        let scale = egui::vec2(size, size * angle.cos().sqrt());
        let center = rect.center() + egui::vec2(0.0, RADIUS * angle.sin());
        let origin = center - galley.size() * scale / 2.0;
        scale_galley(std::sync::Arc::make_mut(&mut galley), scale);
        painter.galley(origin, galley, color.gamma_multiply((1.0 - (angle / HORIZON).powi(2)).powf(1.5)));
    }
    response
}

/// Stretches laid-out text. Font sizes can't do this: they'd scale both ways alike, and in steps.
fn scale_galley(galley: &mut egui::Galley, scale: egui::Vec2) {
    for placed in &mut galley.rows {
        placed.pos = (placed.pos.to_vec2() * scale).to_pos2();
        let visuals = &mut std::sync::Arc::make_mut(&mut placed.row).visuals;
        for vertex in &mut visuals.mesh.vertices {
            vertex.pos = (vertex.pos.to_vec2() * scale).to_pos2();
        }
        visuals.mesh_bounds = visuals.mesh.calc_bounds();
    }
}
