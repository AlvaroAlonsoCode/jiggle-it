use std::sync::Arc;

use eframe::egui;
use global_hotkey::GlobalHotKeyManager;

use super::banner::accessibility_banner;
use super::options::Options;
use super::theme::{GAP, MARGIN, WINDOW_WIDTH};
use super::toggle_button::toggle_button;
use crate::app::Jiggler;
use crate::platform::accessibility;
use crate::platform::glass::Glass;

/// Room for the traffic lights, since the content runs under the title bar.
const TITLE_BAR: f32 = 40.0;

pub struct Window {
    jiggler: Arc<Jiggler>,
    options: Options,
    glass: Option<Glass>,
    _hotkeys: Option<GlobalHotKeyManager>,
}

impl Window {
    pub fn new(jiggler: Arc<Jiggler>, glass: Option<Glass>, hotkeys: Option<GlobalHotKeyManager>) -> Self {
        Self { jiggler, options: Options::default(), glass, _hotkeys: hotkeys }
    }
}

pub fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Jiggle It!")
            .with_inner_size([WINDOW_WIDTH, 300.0])
            .with_resizable(false)
            .with_transparent(true)
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png"))
                    .expect("valid icon png"),
            ),
        ..Default::default()
    }
}

/// Brings the window back after it was closed to the menu bar.
pub fn open(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Closing the window keeps the app in the menu bar; quit from there.
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let running = self.jiggler.is_running();
        let margin = egui::Margin { top: TITLE_BAR as i8, ..egui::Margin::same(MARGIN as i8) };
        let panel = egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(margin))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                toggle_button(ui, &self.jiggler, running);
                ui.add_space(GAP);

                if !accessibility::is_allowed() {
                    accessibility_banner(ui);
                    ui.add_space(GAP);
                }
                // The panel itself always fills the window, so measure to the last widget.
                self.options.show(ui, &self.jiggler, running)
            });

        // Fit the window to its content, which grows when the Accessibility banner shows.
        let height = (panel.inner + MARGIN).round();
        let current = ui.ctx().input(|i| i.viewport().inner_rect.map(|r| r.height()));
        if current.is_some_and(|h| (h - height).abs() > 1.0) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(WINDOW_WIDTH, height)));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let Some(glass) = &mut self.glass else { return };
        for view in &output.platform_output.embedded_views {
            if let Some(look) = ctx.data(|d| d.get_temp(view.id)) {
                glass.place(view.id, view.rect, ctx.zoom_factor(), look);
            }
        }
    }
}
