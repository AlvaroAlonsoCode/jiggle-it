use eframe::egui;

/// The teal from the app icon.
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(0x1D, 0xA3, 0x74);
pub const WINDOW_WIDTH: f32 = 340.0;
pub const MARGIN: f32 = 16.0;
/// Between blocks, and between a card's edge and what's in it.
pub const GAP: f32 = 12.0;
pub const CARD_RADIUS: f32 = 20.0;

/// White on dark, black on light: the translucent layer macOS puts under controls.
pub fn overlay(visuals: &egui::Visuals, alpha: u8) -> egui::Color32 {
    if visuals.dark_mode { egui::Color32::from_white_alpha(alpha) } else { egui::Color32::from_black_alpha(alpha) }
}

pub fn semibold(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).size(size).variation("wght", 600.0)
}

pub fn setup(ctx: &egui::Context) {
    setup_font(ctx);
    setup_style(ctx);
}

/// Use San Francisco, falling back to egui's own font if Apple ever moves the file.
fn setup_font(ctx: &egui::Context) {
    let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNS.ttf") else { return };
    let mut font = egui::FontData::from_owned(bytes);
    font.tweak.hinting = Some(false);
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("SF".to_owned(), std::sync::Arc::new(font));
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "SF".to_owned());
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.selection.bg_fill = ACCENT;
        v.extreme_bg_color = overlay(v, 20);
        let fills = [overlay(v, 24), overlay(v, 38), overlay(v, 54)];
        let w = &mut v.widgets;
        for (state, fill) in [&mut w.inactive, &mut w.hovered, &mut w.active].into_iter().zip(fills) {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = egui::Stroke::NONE;
            state.corner_radius = 255.0.into();
            state.expansion = 0.0;
        }
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.interact_size.y = 26.0;
        for (kind, size) in [(egui::TextStyle::Body, 13.0), (egui::TextStyle::Button, 13.0), (egui::TextStyle::Small, 11.0)] {
            style.text_styles.insert(kind, egui::FontId::proportional(size));
        }
    });
}
