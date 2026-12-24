use std::thread;
use std::time::Duration;

use eframe::egui;

use super::theme::GAP;
use super::widgets::{CAPSULE_HEIGHT, card, glass_capsule, switch, wheel};
use crate::app::Jiggler;
use crate::domain::session::Settings;
use crate::platform::pointer;

const SECONDS: [u32; 23] =
    [5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 90, 120, 150, 180, 240, 300, 360, 420, 480, 540, 600];
const DISTANCES: [u32; 28] = [
    10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 150, 200, 250, 300, 350, 400, 450, 500, 550, 600, 650, 700, 750, 800,
    850, 900, 950, 1000,
];

/// What the wheels and the switch are set to.
pub struct Options {
    limited: bool,
    limit_minutes: u32,
    interval_secs: u32,
    distance: u32,
}

impl Default for Options {
    fn default() -> Self {
        let Settings { limit, interval, distance } = Settings::default();
        Self {
            limited: limit.is_some(),
            limit_minutes: limit.map_or(60, |limit| (limit.as_secs() / 60) as u32),
            interval_secs: interval.as_secs() as u32,
            distance: distance as u32,
        }
    }
}

impl Options {
    fn settings(&self) -> Settings {
        Settings {
            limit: self.limited.then(|| Duration::from_secs(self.limit_minutes as u64 * 60)),
            interval: Duration::from_secs(self.interval_secs as u64),
            distance: self.distance as f64,
        }
    }

    /// Returns the bottom edge of the options.
    pub fn show(&mut self, ui: &mut egui::Ui, jiggler: &Jiggler, running: bool) -> f32 {
        let mut changed = false;
        let response = ui.add_enabled_ui(!running, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
            ui.horizontal(|ui| {
                card(ui, "Every", |_| {}, |ui, rect| {
                    changed |= wheel(ui, rect, "Every", &mut self.interval_secs, &SECONDS, |s| format!("{s} s"))
                        .on_hover_text("Moves only after this long without your input; each wait varies by up to 40% either way")
                        .changed();
                });
                card(ui, "Distance", |_| {}, |ui, rect| {
                    changed |= wheel(ui, rect, "Distance", &mut self.distance, &DISTANCES, |d| format!("{d} px"))
                        .on_hover_text("Each move goes between half and one and a half times this")
                        .changed();
                });
            });
            ui.horizontal(|ui| {
                let mut limited = self.limited;
                card(
                    ui,
                    "Stop after",
                    |ui| {
                        switch(ui, &mut limited, "Stop after");
                    },
                    |ui, rect| {
                        ui.add_enabled_ui(self.limited, |ui| {
                            // Every quarter of an hour, up to a day.
                            let quarters: [u32; 96] = std::array::from_fn(|i| (i as u32 + 1) * 15);
                            changed |= wheel(ui, rect, "Stop after", &mut self.limit_minutes, &quarters, |m| {
                                match (m / 60, m % 60) {
                                    (0, m) => format!("{m} min"),
                                    (h, 0) => format!("{h} h"),
                                    (h, m) => format!("{h} h {m} min"),
                                }
                            })
                            .changed();
                        });
                    },
                );
                changed |= limited != self.limited;
                self.limited = limited;
                card(ui, "Test", |_| {}, |ui, rect| {
                    // In line with the values selected on the wheels.
                    let capsule = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), CAPSULE_HEIGHT));
                    let id = ui.scope_id().with("move once");
                    let response = ui.interact(capsule, id, egui::Sense::click());
                    let enabled = ui.is_enabled();
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, "Move once")
                    });
                    glass_capsule(ui, id.with("glass"), &response, capsule, false);
                    let color = ui.visuals().strong_text_color();
                    let text = egui::Label::new(egui::RichText::new("Move once").color(color)).selectable(false);
                    ui.put(capsule, text);
                    if response.on_hover_text("Move the pointer once now").clicked() {
                        let distance = self.distance as f64;
                        thread::spawn(move || pointer::jiggle(distance));
                    }
                });
            });
        });
        if changed {
            jiggler.configure(self.settings());
        }
        // By the pointer, because next to the options it would cover the toggle button.
        egui::Tooltip::for_disabled(&response.response)
            .at_pointer()
            .show(|ui| ui.label("Stop jiggling to change these"));
        response.response.rect.bottom()
    }
}
